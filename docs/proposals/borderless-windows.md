# Borderless windows

| Status | Idea (taken out of the window menu in v0.4.17: it worked for some apps and not others) |
|---|---|
| Size | Small–Medium (small to bring back; medium to make it dependable across kinds of app) |
| Depends on | — |
| Related | — |
| Mockups | — |
| Breaks a rule | none |

## Why
In Interactive mode, a window's menu on a tile preview could hide another app's title
bar and frame, so only its content showed on a screen: a picture in a viewer, a page in a
browser, a dashboard without the app around it. It was taken out because it was
inconsistent: classic Win32 apps lost their frame, but apps that draw their own title bar
(browsers, Store apps, Electron apps) often didn't change, or changed only until they
redrew, and the way back depended on the app.

## Options weighed
- **Window styles** (what was built): save the window's style and extended style on the
  window itself (window properties), clear `WS_CAPTION | WS_THICKFRAME` and the edge
  styles, `SetWindowPos(SWP_FRAMECHANGED)`; the same in reverse to put them back. Simple;
  no effect on apps that draw their own frame.
- **Crop in a Seraphim window**: show the window's content through Windows Graphics
  Capture in a borderless Seraphim window over it, cropped to its client area. Works
  for every app, but it's a copy (latency, no typing into it), not the app itself.
- **The app's own full screen** (F11, Shift+F5): already in the menu, and dependable
  where an app has one.

## Decided
1. Not offered until it works the same way for the kinds of app people use on a stage
   (browsers, PowerPoint, picture and video viewers).

## How it fits the code
`seraphim-win::winlist` (`WindowCommand`, the style change and its way back), the
window menu in `views/canvas.rs`, a colour of its own in Settings → Appearance if it
needs one (On Top has the purple now).

## Phases
| | What | Checked by |
|---|---|---|
| 1 | Which apps keep a frame with the styles cleared, listed by trying them | a table here |
| 2 | Whichever option covers them, behind the menu item again | by eye, on Windows |

## Still open
- Is a cropped copy (option 2) good enough where the style change does nothing?
- Should a borderless window also be kept on top, or is that the person's choice?
