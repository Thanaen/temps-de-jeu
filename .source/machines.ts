import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import type { Context } from '@tanstack-source/ci'

// Source n'a que des machines Linux, et Docker n'y tourne pas dans une PR. Le reste se fait sur celles de
// GitHub : on y lance .github/workflows/machines.yml, qui vient chercher le commit ici, puis on lit son résultat.

/** Ce que demande un job qui parle à GitHub. Le jeton ne peut que lancer et lire les workflows du miroir. */
export const machines = {
  environment: 'machines',
  secrets: { GITHUB_ACTIONS_TOKEN: {} },
  egress: ['api.github.com'],
}

const actions = 'https://api.github.com/repos/Thanaen/temps-de-jeu/actions'

type Essai = { tache: 'essais' | 'version'; cle: string; groupe: string }
type Run = { id: number; display_title: string; conclusion: string | null; html_url: string; run_attempt: number }

const api = async (ctx: Context, path: string, body?: unknown) => {
  const get = body === undefined
  for (let essai = 1; ; essai++) {
    const answer = await fetch(`${actions}/${path}`, {
      method: get ? 'GET' : 'POST',
      headers: { Authorization: `Bearer ${ctx.secrets.GITHUB_ACTIONS_TOKEN}`, Accept: 'application/vnd.github+json' },
      body: get ? undefined : JSON.stringify(body),
    }).catch((error) => new Response(String(error), { status: 503 }))
    const text = await answer.text()
    if (answer.ok) return text === '' ? undefined : JSON.parse(text)
    // Une lecture ratée se refait ; une demande, peut-être reçue, jamais.
    const passager = answer.status >= 500 || answer.status === 429
    if (!get || !passager || essai === 5) throw new Error(`GitHub, ${path} : ${answer.status} ${text}`)
    await pause(15)
  }
}

const pause = (seconds: number) => new Promise((done) => setTimeout(done, seconds * 1000))

/** Un commit qui ne change que ces fichiers n'a rien à faire essayer de nouveau. */
const textes = /^(docs|specs|changes|\.specify|\.claude|\.source)\/|\.md$/

/** Les essais du commit courant. Leur clé est l'empreinte du code : la fusion d'une PR à jour reprend ceux de la PR. */
export const essais = (ctx: Context): Essai => {
  const files = execFileSync('git', ['ls-tree', '-r', 'HEAD'], { encoding: 'utf8', maxBuffer: 2 ** 26 }).split('\n')
  const code = files.filter((line) => !textes.test(line.split('\t')[1] ?? ''))
  const cle = createHash('sha256').update(code.join('\n')).digest('hex').slice(0, 40)
  // Un commit poussé sur une PR annule les essais du précédent.
  return { tache: 'essais', cle, groupe: ctx.event === 'pull_request' ? ctx.ref : cle }
}

const find = async (ctx: Context, { tache, cle }: Essai): Promise<Run | undefined> => {
  const { workflow_runs } = await api(ctx, 'workflows/machines.yml/runs?branch=main&event=workflow_dispatch&per_page=100')
  return workflow_runs.find((run: Run) => run.display_title === `${tache} ${cle}`)
}

/** Lance l'essai et rend son run, ou celui qui tourne déjà. Un essai réussi ne se refait pas, une version si. */
export const lancer = async (ctx: Context, essai: Essai): Promise<Run> => {
  const known = await find(ctx, essai)
  if (known && (known.conclusion === null || (known.conclusion === 'success' && essai.tache === 'essais'))) return known
  const commit = (await ctx.sh`git rev-parse HEAD`).stdout.trim()
  await api(ctx, 'workflows/machines.yml/dispatches', { ref: 'main', inputs: { ...essai, commit } })
  for (let i = 0; i < 24; i++) {
    await pause(5)
    const run = await find(ctx, essai)
    if (run && run.id !== known?.id) return run
  }
  throw new Error('GitHub n’a pas lancé les essais.')
}

/** Faute de machine libre, GitHub annule un job sans en lancer une étape : ce n'est pas un échec du code. */
const sansMachine = async (ctx: Context, run: Run) => {
  const { jobs } = await api(ctx, `runs/${run.id}/jobs?per_page=100`)
  const rates = jobs.filter((job: any) => job.conclusion !== 'success' && job.conclusion !== 'skipped')
  return rates.length > 0 && rates.every((job: any) => job.conclusion === 'cancelled' && job.steps.length === 0)
}

/** Attend la fin d'un run, et échoue avec lui. */
export const attendre = async (ctx: Context, id: number | string): Promise<Run> => {
  while (true) {
    const run: Run = await api(ctx, `runs/${id}`)
    if (run.conclusion === 'success') return run
    if (run.conclusion !== null) {
      if (run.conclusion !== 'failure' || run.run_attempt > 3 || !(await sansMachine(ctx, run))) {
        throw new Error(`${run.conclusion} : ${run.html_url}`)
      }
      console.log('GitHub n’avait pas de machine libre : relance.')
      await api(ctx, `runs/${id}/rerun-failed-jobs`, {})
    }
    await pause(20)
  }
}

/** L'adresse d'un fichier que l'essai a déposé, et son empreinte. */
export const fichier = async (ctx: Context, run: Run, name: string) => {
  const { artifacts } = await api(ctx, `runs/${run.id}/artifacts`)
  const found = artifacts.find((artifact: any) => artifact.name === name && !artifact.expired)
  if (!found) throw new Error(`${name} manque : ${run.html_url}`)
  return { url: found.archive_download_url as string, sha256: (found.digest as string).replace('sha256:', '') }
}
