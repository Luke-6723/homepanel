# Interface design

Direction: a sidebar layout, dark by default. A light theme is available in
Settings.

## Layout

- Desktop: a 232px sidebar lists every area. The current area is filled with the
  primary colour. A count beside Overview shows open problems.
- Up to 760px wide: the sidebar becomes a bottom bar with Home, Storage, Docker,
  Shell and More. More opens the remaining areas.
- Overview order: problems with an action each, live readings, disks and pool
  settings, Docker stacks.
- The page title states the situation, for example "3 things need attention".
- Settings for a thing sit beside that thing, not only under Settings.
- Lists of records are tables with ruled rows. Panels are used for forms only.

## Type

Inter for text (15px, 16px in phone controls), Space Grotesk 600 for headings and
500 for large readings. Both are bundled with the panel, never loaded from
another site. Nothing is smaller than 13px.

## Dark theme

| Use | Colour |
|---|---|
| Page | `#17181b` |
| Sidebar and forms | `#212327` |
| Button and field | `#24262b`, border `#7d828e` |
| Text | `#eceef2` |
| Secondary text | `#adb2be` |
| Sidebar links | `#d3d6dd` |
| Row lines | `#3a3d45` |
| Primary action and current area | `#3557d6` with white text |
| Links | `#9db4ff` |
| Usage bar | `#8aa5ff` on `#3d4048` |
| Focus outline | `#b9c8ff`, 3px, 2px offset |
| Failed | `#ffd0c5` on `#5a2018` |
| Warning | `#ffe08a` on `#4b3a0c` |

## Light theme

| Use | Colour |
|---|---|
| Page | `#ffffff` |
| Sidebar and forms | `#eef0f5` |
| Button and field | `#ffffff`, border `#767d8c` |
| Text | `#14161c` |
| Secondary text | `#474e5c` |
| Sidebar links | `#2b303c` |
| Row lines | `#d5d9e2` |
| Primary action, current area, links, usage bar, focus | `#1d3fbb` |
| Usage bar track | `#dde1ea` |
| Failed | `#8a1f0b` on `#fbe3dd` |
| Warning | `#694700` on `#fdf0c8` |

## Controls

40px high on desktop, 44px on phones, 6px corners. One primary button per
section. Every status has a word, not only a colour.
