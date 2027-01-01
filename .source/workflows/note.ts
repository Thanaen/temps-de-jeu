import { defineWorkflow, pullRequest } from '@tanstack-source/ci'

export default defineWorkflow('note', { on: [pullRequest({ types: ['opened', 'synchronize', 'reopened', 'edited'] })] }).job('note', {
  egress: ['source.tanstack.com'],
  timeoutMinutes: 5,
  checkout: { depth: 0 },
  steps: [
    {
      name: 'Une PR feat, fix ou perf ajoute une note dans changes/',
      do: async (ctx) => {
        // Le dépôt est public : sa PR se lit sans jeton.
        const number = ctx.ref.split('/')[2]
        const answer = await fetch(`https://source.tanstack.com/api/v1/repos/Thanaen/temps-de-jeu/pulls/${number}`)
        if (!answer.ok) throw new Error(`PR ${number} : ${answer.status}`)
        const { title } = (await answer.json()) as { title: string }
        await ctx.sh`TITLE=${title} BASE=${ctx.base} bash scripts/check-release-note.sh`
      },
    },
  ],
})
