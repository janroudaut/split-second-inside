# Questions pour l'utilisateur (le superviseur ne bloque jamais dessus)


## Questions de l'agent C (T8) — ne bloquent rien, à trancher quand tu veux
- Faut-il un `Storage` **synchrone via Worker** en plus de l'`async` actuel (lecture d'archives dans le navigateur) ?
- Qui teste `ss-web` **dans un navigateur**, et peut-on y installer le CLI `wasm-bindgen` (installation globale, donc
  je ne le fais pas sans ton accord) ? Sans lui, `ss_web.wasm` (87 Mo en debug) n'est pas utilisable.
- Quelle **chaîne couleur** reproduire (le squelette écrit en linéaire, sans conversion sRGB) ?
- En ultra-wide, **FOV vertical ou horizontal constant** ?
- Faut-il garder le lien `ss-render` → `ssark` mentionné dans `docs/11` (il a disparu du squelette) ?
- Seuils et mapping exacts des manettes dans l'exe d'origine : à lire dans le code d'entrée (`PlayerInput`).
