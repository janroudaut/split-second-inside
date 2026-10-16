# 01 — Premier contact

**Objectif de départ** : porter Split/Second (2010, Black Rock) en Rust sur Windows, avec manettes Xbox récentes,
résolutions élevées, et à terme un éditeur de niveaux. Choix de l'utilisateur : reconstruire le moteur (plutôt qu'un
simple proxy DLL, qui aurait suffi pour manettes + résolution).

## Ce que j'ai regardé (WSL, `/mnt/c/Program Files (x86)/.../Split Second`)
- `SplitSecond.exe` : PE32 x86, 14 Mo, compilé MSVC 2005 (mai 2010). 6,9 Go de données.
- Données : 9 `.ark` dans `data/`, audio FMOD (`.fsb`/`.fev`), vidéos Bink, DLL tierces (FMOD, Bink).
- Imports de l'exe : `d3d9`, `DINPUT8`, `XINPUT1_3` (donc le jeu parle déjà XInput), Winsock, WinInet.
- Chaînes révélatrices : Havok 5.5, Scaleform, zlib 1.2.3, Quazal (réseau), FMOD.
- Une section `.secu` et un point d'entrée dedans : protection SecuROM (voir 05).

## Méthode
`objdump -x`, `strings`, `xxd` — rien d'exotique. Le but était de choisir par où attaquer : le conteneur `.ark`
est indispensable quel que soit le scénario (port, éditeur de niveaux, extraction).
