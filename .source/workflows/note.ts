import { defineWorkflow, pullRequest } from '@tanstack-source/ci'

export default defineWorkflow('note', { on: [pullRequest({ types: ['opened', 'synchronize', 'reopened', 'edited'] })] }).job('note', {
  egress: ['source.tanstack.com'],
  timeoutMinutes: 5,
  checkout: { depth: 0 },
  steps: [
    {
      name: 'Une PR feat, fix ou perf ajoute une note dans changes/',
      do: async (ctx) => {
        // Un job ne reçoit pas le numéro de sa PR : elle se retrouve par sa branche et son commit. Le dépôt est public,
        // elle se lit sans jeton.
        const head = ctx.ref.replace('refs/heads/', '')
        const answer = await fetch(
          `https://source.tanstack.com/api/v1/repos/Thanaen/temps-de-jeu/pulls?state=open&head=${encodeURIComponent(head)}`,
        )
        if (!answer.ok) throw new Error(`PR de ${head} : ${answer.status}`)
        const { items } = (await answer.json()) as { items: { title: string; headSha: string }[] }
        const title = items.find((pull) => pull.headSha === ctx.head)?.title
        if (title === undefined) throw new Error(`Aucune PR ouverte de ${head} au commit ${ctx.head}`)
        await ctx.sh`TITLE=${title} BASE=${ctx.base} bash scripts/check-release-note.sh`
      },
    },
  ],
})
