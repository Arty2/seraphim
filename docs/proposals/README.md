# Proposals: big features for later

Features too large for the next version's plan, kept on `main` so they aren't lost on a
branch. A proposal is a decision record in progress: what it's for, what was weighed,
what's decided and what's still open. Nothing here is a promise to build it; the index
says what's built.

## How a proposal lives

1. **Idea:** one file here, `docs/proposals/<slug>.md`, from the template below. Even
   a page of questions is fine. Commit it to `main` on its own (docs only; it doesn't
   touch the code), so other branches see it.
2. **Designed:** decisions written down, open questions listed, mockups in
   `design/mockups/<slug>.html` (the rule in AGENTS.md: new UI is drawn there first).
   Open questions are put to the owner as interactive questions (a few at a time, each
   with options and a recommended one), and the answers go into **Decided**. Once a
   round is decided, the proposal goes to `main` in a pull request (docs only), so it
   doesn't wait on a branch. Questions left for later stay under **Still open**.
3. **Planned:** picked for a version. Its phases go into that version's plan
   (`docs/plan-<version>.md` or `docs/plan-next.md`), which links back here; the
   proposal stays as the record of why.
4. **Built:** `docs/architecture.md` and `docs/status.md` describe what was made; the
   proposal's status says so and which version shipped it. Keep the file: its reasons
   still explain the code.
5. **Dropped:** status says why, in a line. Keep the file, so the idea isn't
   worked out again from scratch.

Rules:

- One feature per file; the slug is its name everywhere (file, mockup, branch
  `feature/<slug>` or `claude/<slug>-…` if one is started).
- Change a proposal's status in the same commit as the work that changes it.
- Proposals keep the repository's boundaries (AGENTS.md): if one needs to break one (a
  network crate, a proprietary library, something on by default), say so under
  **Breaks a rule** so it's decided on purpose, not slipped in.
- Two proposals that share parts link to each other under **Related** and name which
  one builds the shared part.

## Index

| Proposal | Status | Size | In short |
|---|---|---|---|
| [monitor-controls.md](monitor-controls.md) | Built in part (v0.5.4: the guard and steadier readings) | Medium | A guard against displays whose DDC/CI crashes Windows, steadier readings, laptop brightness, speaker volume, more CLI; the old widget and Table work redone |
| [projector-power.md](projector-power.md) | Built (v0.5.5), to be tried on the projector | Medium | Switch a projector on from its disconnected outline and to standby (two clicks) from the Inspector, over PJLink, once connected in the PJLink tab |
| [anticipated-monitors.md](anticipated-monitors.md) | Built (v0.4.17) | Medium–Large | Displays placed in a setup before they're connected, from the ruler's rectangle; matched by name, resolution or size when one connects |
| [borderless-windows.md](borderless-windows.md) | Idea | Small–Medium | Hide another app's title bar and frame from its window menu; taken out until it works the same across apps |
| [companion.md](companion.md) | Seraphim's part built (v0.5.7); the module built in part, in its own repository | Small | The show run from a Stream Deck through Bitfocus Companion, whose module joins as a Control device |
| [device-camera.md](device-camera.md) | Built, not run on Windows | Large | A device on the network sends its camera, or a laptop its screen, to a display: joined as the remote is, picked on the PC as a camera |
| [device-control.md](device-control.md) | Idea | Medium–Large | Switch on projectors and screens the profile knows (PJLink, DDC/CI power), from the empty number square of a disconnected display |
| [remote-control.md](remote-control.md) | Built in part (v0.5.0) | Large | The Show panel and soundboard from a phone or tablet, served by Seraphim on the local network |
| [screen-reset.md](screen-reset.md) | Built | Small | Clear All in the Show panel: every section of one screen cleared in a click, on a top row after Blackout (the panic button) and FTB; Black stays |
| [startup-widget.md](startup-widget.md) | Designed | Small | With Start with Windows on, a dropdown to start as the widget: Off, or where on the screen |
| [video-sync.md](video-sync.md) | Built (v0.6.2), to be tried on real displays | Medium | Videos of the same length play together on every display that has one, by the PC's clock; subtitles for each display |
| [virtual-duplicate.md](virtual-duplicate.md) | Idea | Medium | A display that shows a live copy of another, or of a joined pair, with its own timer and message over it: a speaker's view |
| [virtual-screens.md](virtual-screens.md) | Built in part (v0.5.0) | Large | Screens with no monitor behind them, shown on the remote's Watch devices: a speaker's timer first, then an overflow room; NDI later |

## Template

```markdown
# <Title>

| Status | Idea · Designed · Planned (vX.Y) · Built (vX.Y) · Dropped (why) |
|---|---|
| Size | Small · Medium · Large (and why) |
| Depends on | … |
| Related | other proposals, plans |
| Mockups | design/mockups/<slug>.html |
| Breaks a rule | none, or which AGENTS.md boundary and why |

## Why
Who it's for and the situation it solves. One paragraph.

## Options weighed
What was considered, wins and trade-offs.

## Decided
Numbered, each a sentence or two.

## How it fits the code
core / win / app / new crate.

## Phases
| | What | Checked by |

## Still open
Questions to answer before it's planned.
```
