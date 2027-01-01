import { artifact, defineWorkflow, manual, pullRequest, schedule } from '@tanstack-source/ci'
import { blood, egress } from '../blood.ts'
import { attendre, fichier, lancer, machines } from '../machines.ts'

const forge = 'source.tanstack.com'
// Le jeton d'un job ne lit pas la CI. Le dépôt est public : on la lit sans jeton, par l'adresse publique.
const open = `https://${forge}/api/v1/repos/Thanaen/temps-de-jeu`

// Publie Temps de Jeu : l'installeur Windows, les AppImages et leurs paquets de mise à jour
// (specs/001-suivi-temps-de-jeu/contracts/packaging.md). Chaque nuit si main a changé, ou tout de suite avec
// `src workflow run release.ts`. Une PR qui touche à la publication construit tout sans rien publier.

const garder = (platform: string) => ({
  ...artifact({ name: `release-${platform}`, paths: ['dist/*'], retentionDays: 1 }),
  if: (ctx: { event: string }) => ctx.event !== 'pull_request',
})

const linux = (arch: 'amd64' | 'arm64', platform: string) =>
  ({
    needs: ['plan'],
    if: (ctx: any) => ctx.needs.plan.outputs.build === 'true',
    arch,
    // La plus ancienne glibc que l'AppImage accepte : 2.35.
    image: 'ubuntu:22.04',
    egress: [
      ...egress,
      'ports.ubuntu.com',
      'apt.llvm.org',
      'keyserver.ubuntu.com',
      'ppa.launchpadcontent.net',
      'api.nuget.org',
      forge,
    ],
    timeoutMinutes: 90,
    checkout: { depth: 0 },
    steps: [
      ...blood('bash scripts/setup-release-linux.sh\napt-get install -y -qq --no-install-recommends dotnet-sdk-8.0'),
      { name: 'Construction', run: `bash scripts/release-files.sh ${platform} dist` },
      garder(platform),
    ],
  }) as const

export default defineWorkflow('release', {
  on: [
    schedule('17 4 * * *'),
    manual(),
    pullRequest({
      paths: [
        '.source/workflows/release.ts',
        '.source/blood.ts',
        '.source/machines.ts',
        '.github/workflows/machines.yml',
        '.github/actions/blood/**',
        'scripts/release*.sh',
        'scripts/set-version.sh',
        'scripts/install-blood-linux.sh',
        'scripts/setup-*-linux.sh',
        'pkg/notices/**',
        'app/package.blood',
        'package.lock',
        'workspace.blood',
      ],
    }),
  ],
  // Deux publications à la fois calculeraient le même numéro.
  cancelOlderRuns: false,
  concurrency: { group: 'release-{ref}' },
})
  .job('plan', {
    timeoutMinutes: 5,
    checkout: { depth: 0 },
    egress: [forge],
    outputs: ['version', 'previous', 'build'],
    steps: [
      {
        name: 'Version à publier',
        do: async (ctx) => {
          const version = (await ctx.sh`bash scripts/release-version.sh`).stdout.trim()
          // Une lecture ratée arrête tout : elle ne vaut jamais « pas encore publiée ».
          const read = async (path: string) => {
            const answer = await fetch(`${open}/${path}`)
            if (answer.status === 404) return undefined
            if (!answer.ok) throw new Error(`${path} : ${answer.status}`)
            return (await answer.json()) as any
          }
          const latest = await read('releases/latest')
          if (latest === undefined) throw new Error('Aucune version publiée : son paquet différentiel manquerait.')
          ctx.setOutput('version', version)
          ctx.setOutput('previous', latest.tag)
          if (ctx.event === 'pull_request') return ctx.setOutput('build', 'true')
          const build = (await read(`releases/tags/v${version}`)) === undefined
          ctx.setOutput('build', String(build))
          if (!build) return ctx.summary(`La version ${version} est déjà publiée.`)
          // Une version s'installe seule chez tout le monde : jamais sans que la CI de ce commit ait réussi.
          const runs = await read(`ci/runs?workflow=ci&ref=${encodeURIComponent('refs/heads/main')}&limit=100`)
          const green = runs.items.some((run: any) => run.event === 'push' && run.headSha === ctx.head && run.conclusion === 'success')
          if (!green) throw new Error(`La CI de ${ctx.head} n'a pas réussi : rien n'est publié.`)
        },
      },
    ],
  })
  .job('linux-x64', linux('amd64', 'linux-x64'))
  .job('linux-arm64', linux('arm64', 'linux-arm64'))
  .job('win-x64', {
    ...machines,
    // GitHub range les fichiers d'un workflow chez l'un de ces vingt hôtes.
    egress: [...machines.egress, ...Array.from({ length: 20 }, (_, i) => `productionresultssa${i}.blob.core.windows.net`)],
    needs: ['plan'],
    if: (ctx) => ctx.needs.plan.outputs.build === 'true',
    timeoutMinutes: 90,
    steps: [
      {
        name: 'Construction chez GitHub',
        do: async (ctx) => {
          const { id } = await lancer(ctx, { tache: 'version', cle: ctx.head, groupe: `version-${ctx.ref}` })
          const run = await attendre(ctx, id)
          const { url, sha256 } = await fichier(ctx, run, 'release-win-x64')
          await ctx.sh`curl -fsSL --retry 3 -H ${`Authorization: Bearer ${ctx.secrets.GITHUB_ACTIONS_TOKEN}`} -o win.zip ${url}`
          await ctx.sh`echo ${`${sha256}  win.zip`} | sha256sum --check --quiet`
          await ctx.sh`unzip -q win.zip -d dist && ls -l dist`
        },
      },
      garder('win-x64'),
    ],
  })
  // À part, pour que seul ce job ait le droit d'écrire dans le dépôt. Toutes les plateformes, ou rien.
  .job('publish', {
    needs: ['plan', 'linux-x64', 'linux-arm64', 'win-x64'],
    if: (ctx) => ctx.event !== 'pull_request',
    timeoutMinutes: 20,
    checkout: { depth: 0 },
    permissions: { push: ['tags'], idToken: true },
    egress: [forge],
    steps: [
      {
        name: 'Fichiers',
        do: async (ctx) => {
          // Le numéro du run n'est donné que dans ce jeton.
          const token = await ctx.idToken({ audience: `https://${forge}` })
          const run = JSON.parse(Buffer.from(token.split('.')[1] ?? '', 'base64url').toString()).run_id
          const answer = await fetch(`${open}/ci/runs/${run}/artifacts`)
          if (!answer.ok) throw new Error(`Fichiers du run : ${answer.status}`)
          const artifacts = (await answer.json()) as { id: string; name: string; job: string }[]
          for (const platform of ['win-x64', 'linux-x64', 'linux-arm64']) {
            const found = artifacts.find((artifact) => artifact.name === `release-${platform}` && artifact.job === platform)
            if (!found) throw new Error(`Les fichiers de ${platform} manquent.`)
            await ctx.sh`curl -fsSL -o files.tar.gz ${`${open}/artifacts/${found.id}`}`
            await ctx.sh`tar xzf files.tar.gz && rm files.tar.gz`
          }
          await ctx.sh`ls -l dist`
        },
      },
      // D'abord un brouillon : la version ne devient la dernière, celle que lisent les copies installées, qu'avec
      // tous ses fichiers.
      {
        name: 'Publication',
        do: async (ctx) => {
          const { version, previous } = ctx.needs.plan.outputs
          await ctx.sh`bash scripts/release-publish.sh ${version} ${previous} dist`
        },
      },
    ],
  })
