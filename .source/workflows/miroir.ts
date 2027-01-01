import { after, defineWorkflow, manual } from '@tanstack-source/ci'

// GitHub garde une copie en lecture seule de main et des versions. Rien n'en revient. Seul un commit dont la CI est
// verte y part : Vercel en déploie le relais, et perso.yml y publie le build perso.
export default defineWorkflow('miroir', {
  on: [
    after('ci', { conclusion: 'success', branches: ['main'] }),
    after('release', { conclusion: 'success', branches: ['main'] }),
    // La CI a besoin du machines.yml de la copie : s'il est cassé, sa correction n'y arrive que par ici (docs/forge.md).
    manual(),
  ],
  cancelOlderRuns: false,
  concurrency: { group: 'miroir' },
}).job('github', {
  environment: 'production',
  secrets: { GITHUB_MIRROR_TOKEN: {} },
  egress: ['source.tanstack.com', 'github.com'],
  timeoutMinutes: 10,
  checkout: { depth: 0 },
  steps: [
    {
      name: 'Copie',
      run: `github=https://github.com/Thanaen/temps-de-jeu.git
git fetch -q --tags origin
git fetch -q "$github" main
# Un vieux run relancé ne fait pas reculer la copie.
if git merge-base --is-ancestor HEAD FETCH_HEAD; then main=FETCH_HEAD; else main=HEAD; fi
basic=$(printf 'x-access-token:%s' "$GITHUB_MIRROR_TOKEN" | base64 -w0)
git -c "http.https://github.com/.extraHeader=Authorization: Basic $basic" push "$github" "$main:refs/heads/main" 'refs/tags/*:refs/tags/*'`,
    },
  ],
})
