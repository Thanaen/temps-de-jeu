import type { Context } from '@tanstack-source/ci'

export const egress = [
  'archive.ubuntu.com',
  'security.ubuntu.com',
  'github.com',
  'raw.githubusercontent.com',
  'objects.githubusercontent.com',
  'release-assets.githubusercontent.com',
  'codeload.github.com',
  // Les bibliothèques C toutes faites des paquets de Blood.
  'anoma.ly',
]

/** Pose ce que `paquets` installe, puis Blood et les dépendances de `package.lock`. */
export const blood = (paquets: string) => [
  {
    name: 'Paquets',
    // La CI ne sort que sur le port 443.
    run: `sed -i 's|http://|https://|' $(grep -rl 'http://' /etc/apt/sources.list /etc/apt/sources.list.d)
# Le miroir d'Ubuntu répond parfois 400 à des demandes envoyées à la file.
printf 'Acquire::Retries "5";\\nAcquire::http::Pipeline-Depth "0";\\n' > /etc/apt/apt.conf.d/99ci
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends ca-certificates curl git gnupg
${paquets}`,
  },
  {
    name: 'Blood',
    do: async (ctx: Context) => {
      await ctx.sh`bash scripts/install-blood-linux.sh`
      ctx.addPath('/root/.blood/bin')
    },
  },
]
