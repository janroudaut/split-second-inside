# Questions pour l'utilisateur (le superviseur ne bloque jamais dessus)


## Questions de l'agent C (T8) — ne bloquent rien, à trancher quand tu veux
- Faut-il un `Storage` **synchrone via Worker** en plus de l'`async` actuel (lecture d'archives dans le navigateur) ?
- Qui teste `ss-web` **dans un navigateur**, et peut-on y installer le CLI `wasm-bindgen` (installation globale, donc
  je ne le fais pas sans ton accord) ? Sans lui, `ss_web.wasm` (87 Mo en debug) n'est pas utilisable.
- Quelle **chaîne couleur** reproduire (le squelette écrit en linéaire, sans conversion sRGB) ?
- En ultra-wide, **FOV vertical ou horizontal constant** ?
- Faut-il garder le lien `ss-render` → `ssark` mentionné dans `docs/11` (il a disparu du squelette) ?
- Seuils et mapping exacts des manettes dans l'exe d'origine : à lire dans le code d'entrée (`PlayerInput`).

## Questions de l'agent B (T6) — techniques, ne bloquent rien
- Que sont les clés de passe (`0xf7748979`…) et les clés/ids `0x…` : quel nom a-t-on hashé (le `h*31+c` d'un nom de passe ne retombe sur aucune chaîne des exports) ?
- Pourquoi les offsets de tirage sont-ils ×4 et les `u64` à mots échangés (héritage d'un format console, gros-boutiste) ?
- Quelle est la variante B de r0108 (en-tête, 24 octets par élément) ?
- Que contiennent les 5 751 `.bin` sans r0108 ? Sont-ce les pixels des textures des SXET ?
- Rôle des `SRDS` toujours vides : le bytecode est-il uniquement dans les `.cxf` ?
- Pourquoi 1 255 petits maillages en demi-flottants sortent-ils de la boîte de leur noeud ?
