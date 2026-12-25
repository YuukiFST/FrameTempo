# Changelog

## 1.2.1 - 2026-12-25

- **Fixed: the FPS could stay below your limit for the whole match.** If you spent the first 30 seconds in a light menu, the latency tuning was made for the menu and left too little time for the match. Every frame ran slightly slow, too little to be noticed. In our test a 165 FPS limit delivered 153.5 and a 240 one delivered 230. Both now hold the limit.
- **The tuning is now checked for as long as you play**, not only in the first seconds. When the FPS drops 0.5% below the limit it is undone in about a second and measured again for the match, so the latency goes down again: 3.1 ms at both 165 and 240 FPS in our test, against 6.2 and 4.4 ms without it.
- **Good tunings last longer:** a single hitch, switching windows or changing the limit during a match should no longer throw them away.
- **Suggested limits for 165 and 240 Hz** monitors in the README, and the comparison redone at 165 and 240 FPS.

## 1.2.0 - 2026-12-25

- **Much lower latency when the graphics card is at its limit:** frames used to pile up in front of it. FrameTempo now empties that queue through RTSS's Reflex mode, from 38.6 to 11.5 ms in our test, using more CPU while it lasts.
- **Smoother in games heavy on the graphics card:** the tuning now counts the card's time too. The pace error on the screen fell from about 1.4 to 0.1 ms.
- **Real latency in the title bar** on NVIDIA cards.
- **Removed: the experimental latency reduction on AMD and Intel cards**, because it could hurt the pace without anything showing it. Precise keeps its exact pace on them.

## 1.1.0 - 2026-12-25

- **Fixed: the latency tuning could delay frames and lower the FPS** in games with a variable load. It now measures 30 seconds of play before changing anything.
- **Less CPU** than RTSS front edge at 60 and 144 FPS.
- **New window:** one row per game, with the limit set by dragging the game's icon or typing a number.
- **New logo.**

## 1.0.0 - 2026-12-24

- First version: an FPS limit per game, with an exact pace and automatically reduced latency.
