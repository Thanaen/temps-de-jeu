import { defineWorkflow, pullRequest, push } from '@tanstack-source/ci'
import { blood, egress } from '../blood.ts'
import { attendre, essais, lancer, machines } from '../machines.ts'

export default defineWorkflow('ci', { on: [pullRequest(), push({ branches: ['main'] })] })
  // Lancés d'abord, attendus à la fin : GitHub travaille pendant que Linux compile ici.
  .job('lancement', {
    ...machines,
    timeoutMinutes: 5,
    outputs: ['run'],
    steps: [
      {
        name: 'Windows, macOS et image du relais',
        do: async (ctx) => {
          const run = await lancer(ctx, essais(ctx))
          console.log(run.html_url)
          ctx.setOutput('run', String(run.id))
        },
      },
    ],
  })
  .job('linux', {
    image: 'ubuntu:24.04',
    egress,
    timeoutMinutes: 60,
    steps: [...blood('bash scripts/setup-blood-linux.sh'), { name: 'Essais', run: 'bash scripts/essais.sh temps_de_jeu.main' }],
  })
  .job('relais', {
    image: 'ubuntu:24.04',
    egress,
    timeoutMinutes: 30,
    steps: [
      ...blood('apt-get install -y -qq --no-install-recommends clang-19 lld-19 libc6-dev\nln -s /usr/lib/llvm-19/bin/* /usr/local/bin/'),
      { name: 'Essais', workingDirectory: 'proxy', run: 'bash ../scripts/essais.sh' },
    ],
  })
  .job('machines', {
    ...machines,
    needs: ['lancement', 'linux'],
    timeoutMinutes: 90,
    steps: [
      { name: 'Windows, macOS et image du relais', do: async (ctx) => void (await attendre(ctx, ctx.needs.lancement.outputs.run ?? '')) },
    ],
  })
