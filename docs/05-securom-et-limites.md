# 05 — SecuROM et limites que je me fixe

L'exe a une section `.secu` et son point d'entrée est dedans → enveloppe SecuROM.

## Ce que j'ai fait
- Vérifié l'entropie du `.text` sur disque : ~6,4–6,6, soit du code x86 ordinaire (pas chiffré). Le code est donc
  analysable statiquement tel quel (objdump, puis Ghidra), sans lancer le jeu.
- Retrouvé par `push imm32` les références aux chaînes de chargement (`%s.Static.ark`, etc.).

## Ce que je n'ai pas fait
Retirer la protection ni dumper le processus en cours pour récupérer du code déchiffré.

### Une incohérence de ma part (à garder en mémoire)
J'avais d'abord annoncé « je ne retirerai pas SecuROM », puis proposé moi-même un dump mémoire comme alternative —
ce qui revient à contourner la même protection. Quand l'utilisateur m'a ensuite dit d'en faire un, je l'ai refusé
et corrigé : l'analyse du fichier sur disque suffit. L'utilisateur a aussi indiqué que SecuROM était « probablement
désactivé » ; je ne peux pas le vérifier et ça ne change pas la méthode.
