# TODO: the list the user agreed (2026-12-26)

The user said "then lets do it" to this list. Work it **in order, one item at a time**.

## How to work it (user, 2026-12-25 and 26)

- Features work **without Lua and as native as possible**: rebuild in Rust, use the game's own screens and
  functions, check the decompile and pak first. Never offer a Lua fix or a mod-added panel as an option.
- **Do not skip or move on** without saying so right away, with the reason. Done means seen working in the game.
- Anything untested or odd found along the way is part of the item: finish it before the item is marked done,
  do not report it and stop (user, 2026-12-26).
- The user does not watch the work. Report in plain words: what they would see in the game, then what changed.
  No project shorthand.

## Friends and side bar
1. ~~Add real people: find, send, accept, reject, remove~~ Done 2026-12-26, seen in game (needs a signed-in account)
2. ~~Block people and see the blocked list~~ Done 2026-12-26, seen in game (needs a signed-in account)
3. ~~See who is online~~ Done 2026-12-26, seen in game (needs a signed-in account)
4. Invite a friend to your crew
5. Chat
6. Mail
7. Search box and friend finder

## Guilds
8. Create, join, leave and invite
9. Ranks, members and guild progress (replaces the made-up "Test Guild")

## Progress and scores
10. Prestige
11. Leaderboards and tournaments (never tried on screen; records are probably in memory only)
12. Loot count on the end screen (never tried)

## Playing together
13. Raid together with a friend
14. Real matchmaking
15. Friends fighting each other (PvP), as a choice

## Replace the old Lua mod
16. Raid start and finish (includes the after-raid panel that says "Left" after a ship escape)
17. Contracts and missions
18. Enemies
19. Rival crews and ships
20. Your own crew
21. Map
22. Weapons, items and traders (includes upstream `repair_inventory`, #239, not ported)
23. World objects, such as doors and mines
24. Menus and extras
25. One in-game overlay for the mod's own controls

## Speed and graphics
26. Stutter
27. FSR, DLSS, XeSS
28. Frame generation

## Server and launcher
29. The launcher starts the server
30. The new (Tauri) launcher
31. Web dashboard
32. Server on a separate machine
33. Encrypted connection, slow password hashing, sign-ins that expire

## Before other people use it
34. Windows support
35. Ownership check
36. Permission from the upstream mod's author
37. Clean git history before the first push

## Later ideas
38. Players add their own mods
39. Bots on a separate game host
40. Custom maps, starting a raid on foot
