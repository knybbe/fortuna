# Fortuna — Specification (v0.1.0 Preview)

## 1. Overview
**Fortuna** is a browser adaptation of the classic Finnish wooden marble bagatelle game (59 × 30 × 4 cm tilted board, 10 glass marbles, wooden shooting stick, iron nails, scoring holes and nail pens), built in **Rust + macroquad (3D)** compiled to WebAssembly for **Newborg Game Labs**.

- **Brand & Licence:** Proprietary (Copyright © 2026 Kim Nyberg). Labelled **Preview**. Do **not** copy Juho Jussila or Jukka logos or trademarked names.
- **Visual Direction:** Retro 1970s Finnish board-game-box aesthetic matching Korona — warm varnished birch/pine plywood, lacquered vermilion-red or forest-green outer rim, brass/iron nails with subtle specular highlights, glossy coloured glass marbles, period geometric typography, and Yearly Labs light/dark page chrome.
- **Camera:** Tilted 3D perspective camera (`Camera3D`) looking slightly up the sloped wooden board from the player's vantage point, with subtle depth shadows, 3D rim walls, 3D nails, recessed scoring holes, and a 3D wooden shooting stick in the right-hand launch ramp.
- **Phone-First:** Designed first for phone portrait (~360–412 px) with touch swipe-up-the-ramp shooting, and cleanly responsive on phone landscape (~844×390), tablet (~820×1180), and desktop (~1440×900) in both light and dark modes.

---

## 2. Physical Dimensions & Coordinate System
Board logical coordinates in centimetres (cm), matching the real 59 × 30 cm board:
- `BOARD_W = 30.0` cm (X from `-15.0` left wall to `+15.0` right outer wall)
- `BOARD_L = 59.0` cm (Y from `0.0` bottom trough edge to `59.0` top arch apex)
- **Top Arch:** Semicircular outer wall centred at `(0.0, 44.0)` with radius `R_ARCH = 15.0` cm, tangent to the left wall `x = -15.0` and right outer wall `x = +15.0`.
- **Shooter Ramp (Right Lane):**
  - Inner divider rail at `x = 11.4` cm, running from `y = 4.0` cm up to `y = 42.5` cm (open at top into the arch curve so marbles launched up the ramp sweep smoothly around the semicircular arch and cascade down through the pins!).
  - Ramp lane spans `x ∈ [11.7, 14.7]` cm (width `3.0` cm), resting ball start position at `(13.2, 7.5)` cm.
  - Bottom ball trough ("kuulavarasto") spans `y ∈ [0.0, 4.0]` cm; any marble crossing below `y = 4.2` cm in the playfield (`x < 11.4`) is **spent** (rolls into the bottom trough and stops).
- **Glass Marbles:** Diameter `1.50` cm (`MARBLE_R = 0.75` cm), 10 marbles per player turn (classic blue/amber/emerald/ruby translucent-look glass colours per player).
- **Iron Nails:** Pin radius `NAIL_R = 0.16` cm, height `1.6` cm above the board surface, brass/iron colour with metallic head.
- **Scoring Holes:** Recessed circular pockets with radius `HOLE_R = 1.05` cm (slightly larger than marble radius so a slow-to-medium ball drops in and stays captured, while a very fast ball can skim across the lip!).

---

## 3. Physics Simulation (2D Tilted Plane, Fixed-Timestep)
Documented & tuned constants in `src/physics.rs`:
- Fixed substep `DT = 1.0 / 240.0` s (with max frame delta clamped to `0.05` s so low-FPS or backgrounded tabs never tunnel).
- **Board Tilt:** `TILT_DEG = 6.5°` -> gravity along -Y slope `G_SLOPE = 981.0 * sin(6.5°) ≈ 111.0 cm/s²`.
- **Rolling Friction / Drag:**
  - Linear viscous damping `DRAG = 0.18 /s` + rolling resistance deceleration `ROLL_FRIC = 6.5 cm/s²` when moving.
- **Restitution (Bounciness):**
  - Marble vs Iron Nail: `E_NAIL = 0.68` (lively, slightly chaotic pinball-like clatter!) + tiny deterministic tangent micro-jitter (`±0.8%` impulse perturbation) so identical shots still feel organic without breaking determinism for a given seed.
  - Marble vs Wooden Wall / Arch / Divider Rail: `E_WALL = 0.58`.
  - Marble vs Marble (captured marbles in nail pens or active marbles): `E_MARBLE = 0.82` (glass-on-glass clack! Note: marbles settled in a **hole** stay locked in that hole; marbles caught in a **nail pen** remain physical objects that other marbles can collide with or even knock into/out of pens, just like real Fortuna!).
- **Launch Velocity:**
  - Shot power `p ∈ [0.0, 1.0]` maps to initial upward ramp velocity `v_y = V_MIN + p * (V_MAX - V_MIN)` where `V_MIN = 88.0 cm/s` and `V_MAX = 178.0 cm/s`.
  - A gentle shot (`p ≈ 0.25–0.45`) barely clears the top right arch and drops down the right side; a medium shot (`p ≈ 0.50–0.75`) sweeps across the top center; a strong shot (`p ≈ 0.80–1.0`) whips all the way around to the left side!
- **Hole Capture:**
  - When a marble's center enters `dist < HOLE_R * 0.92` of an unoccupied scoring hole and its speed is `< 58.0 cm/s`, it is gently pulled toward the hole center and captured once speed `< 18.0 cm/s` (or immediately if `dist < HOLE_R * 0.55` and speed `< 42.0 cm/s`).
  - Once captured in a hole, the marble sits recessed in the hole, awards that hole's score, and cannot be dislodged (other marbles roll over/deflect lightly off the rim).
- **Nail Pen Scoring:**
  - A nail pen is a U-shaped or semicircular arc of nails open at the top, with a defined scoring zone polygon/circle inside the arc.
  - When a marble comes to rest (speed `< 1.2 cm/s` for `0.45` s) inside a nail pen zone, it settles and scores that pen's value.
- **Anti-Stuck Watchdog:**
  - If an active marble has speed `< 1.2 cm/s` for `0.55` s anywhere on the board:
    - If inside a nail pen or special zone (Square / Triangle) -> resolve that zone!
    - If stuck in the shooter lane (shot too weak to clear the top) -> roll smoothly back to the launch spot and let the player re-shoot without wasting the ball!
    - If balanced precariously on a nail outside any pen -> apply a tiny downward nudge (`3.5 cm/s`) so a ball never freezes mid-board.
  - Hard safety cap: `14.0` s max per single ball flight before settling.

---

## 4. Boards (4 Playable Boards)
All 4 boards are selectable on the Title / Setup screen and from the Board selector:

### Board 1: **Classic J350** (Default)
Faithful to the classic Finnish Juho Jussila J350 rules (Wikipedia + Jussila birch & vermilion-red rim):
- **Appearance:** Natural varnished birch plywood, vermilion-red rim & divider rail, red-rimmed recessed holes, brass nails, bold retro black numerals.
- **Special J350 Zones (exact official rules):**
  - **Right Square** (on the right mid-field near `x = 8.4, y = 26.5`, marked with a red/black painted square & `5 / 50`):
    - **Touch** the square while rolling -> **+5 bonus points** (once per ball, subtle chime & floating `+5` popup).
    - **Stay / come to rest** inside the square -> **+50 points** and the marble moves to the **50-pen** (or locks in the 50 zone)!
  - **Left Triangle** (on the left mid-field near `x = -11.0, y = 26.5`, marked with a painted triangle & `↺`):
    - **Touch** the triangle while rolling -> **replay this ball** (ball returned to shooter queue after it finishes rolling, with toast `Triangle touch: +1 ball!`).
    - **Stay / come to rest** inside the triangle -> **return this ball PLUS all balls rolled down so far** (all spent/non-hole-locked or rolled-down marbles return to the player's queue, toast `Triangle jackpot! All balls returned!`, capped at max 20 extra balls per turn to prevent infinite loops).
- **Holes & Nail Pens:**
  - Top arch hole `10`, upper nail pen `20 / 25 / 20`, upper flank holes `25` & `25`, center hole `20`.
  - Middle 3-cup nail pen `75 / 50 / 75`, mid flank holes `50` & `50`, center hole `125`.
  - Lower-mid nail pen `75 / 75`, lower center hole `150`, lower-left hole `90`, bottom-left pen `125`, lower-right holes `100` & `100`.
  - Flanking deflector nails along the walls and above holes for classic lively bounce.

### Board 2: **Vintage 150 (Lusto)**
Faithful copy of the authentic Finnish museum board at Lusto — Suomen Metsämuseo (`lusto.knp-7699`), matching Kim's remembered board with scores **10, 20, 25, 50, 75, 90, 100, 125, 150**:
- **Appearance:** Deep vintage forest-green lacquered board & rim, dark espresso wood divider & trough rails, crisp off-white painted numerals, iron nails.
- **Exact Layout (top to bottom):**
  - Top center hole: **10**
  - Top 3-cup nail pen: **100** (left) | **25** (center) | **10** (right)
  - Upper row holes: **20** (left), **25** (center), **20** (right)
  - Upper-mid 3-cup nail pen: **75** (left) | **50** (center) | **25** (right)
  - Mid row holes: **50** (left), **150** (center), **50** (right)
  - Lower-mid 3-cup nail pen: **5** (left) | **125** (center) | **25** (right)
  - Lower row holes: **75** (left), **150** (center), **100** (right)
  - Bottom 3-cup nail pen: **125** (left) | **75** (center) | **125** (right)
  - Bottom corner holes: **90** (bottom-left), **100** (bottom-right)
  - Flanking wall nails & deflector pins matching the museum photo.

### Board 3: **Kultakarsina (Salon)**
1970s luxury Finnish salon edition — warm honey-oak / walnut veneer, brass rim trim, narrow high-reward pens:
- Features stacked diamond pin funnels leading into high-value pens (`50`, `100`, `150`, `200`) and guarded corner holes (`30`, `60`, `120`, `175`).

### Board 4: **Pikkufortuna (Sprint)**
Compact, fast-paced chaotic birch & mustard-gold 1970s retro edition:
- Dense staggered pin cascades ("Galton-style" upper field), wide central funnel, rapid scoring holes (`15`, `30`, `60`, `80`, `100`, `150`), and two side rebound gates.

---

## 5. Game Modes, Turn Flow & AI
- **Player Setup:**
  - **Solo** (1 human, chasing personal bests on the local High Score table)
  - **2, 3, or 4 Players** — each seat can be toggled between **Human** (pass-and-play on one device) and **AI** (with difficulty: **Easy**, **Normal**, **Hard**).
  - Each player shoots all **10 balls** one at a time in their turn (classic Fortuna rules). When all players finish their 10 balls, the **Match Summary** shows final scores, winner, new high-score badge, and **Play Again** / **Change Setup** buttons.
- **AI Opponents:**
  - AI visually pulls back the wooden shooting stick on the ramp for ~0.55 s and launches with a chosen power:
    - **Easy:** Wide random power spread (`0.25..0.95`), occasional weak/overpowered shots.
    - **Normal:** Targets productive medium-high arcs (`0.42..0.82`) with moderate variance.
    - **Hard:** Uses pre-tuned sweet-spot power bands per board (aiming for high-value pens/holes and J350 Triangle/Square) with tight variance.
  - Spacebar or tapping **"Skip AI"** accelerates the AI shot animation (2.5× fast-forward) without skipping physics!

---

## 6. Controls (Phone-First + Desktop)
1. **Phone / Touch (Primary):**
   - **Swipe up the ramp** (anywhere on the right third of the screen or directly on the launch lane):
     - Either a **quick upward flick/swipe** (swipe velocity & vertical distance set power `0..1`, launching immediately on release), OR **press-drag-back & release** / **press-and-hold-drag-up** with a live glowing power meter next to the stick so both flick and precision players have great feel!
     - Specifically:
       - If the user drags **upward** (`dy < -18px`) and releases: launch with power proportional to upward swipe speed & distance!
       - If the user drags **downward** (pulling the stick back, `dy > 14px`) and releases: launch with power proportional to pull-back distance (like a classic plunger/stick)!
       - Show a subtle animated arrow hint on the ramp before the first shot: `Swipe up to shoot` (disappears once the player shoots).
2. **Mouse (Desktop):**
   - Drag upward on the ramp (flick up) OR pull back and release; visual stick retracts/pushes and power gauge fills smoothly.
3. **Keyboard (Desktop & Accessibility):**
   - **Hold `Space` or `Enter` or `ArrowUp`** to charge shot power (oscillating or ramping smoothly `0% -> 100%`), release to shoot!
   - `H` -> Rules / Help sheet, `L` -> High Scores, `M` -> Mute audio, `R` -> Restart match, `Escape` -> Close modal / back.

---

## 7. Audio (Wooden Clack & Retro Acoustics)
- Synthesised in Rust (PCM WAV buffers generated at runtime in memory, zero external audio assets, lazy-initialised on first user gesture so page load is instant and WASM stays tiny!):
  - **Stick Launch Clack:** Warm resonant woody tap (short filtered noise burst + 380 Hz / 820 Hz damped wood body).
  - **Nail Ping:** Crisp short metallic-wood tick (high-Q 2400 Hz + 3900 Hz transient, pitch slightly varied with impact speed, rate-limited so rapid pin cascades sound lively without clipping).
  - **Wall Thud:** Muted low-mid wood knock (220 Hz damped sine + short noise).
  - **Marble-on-Marble Clack:** Sharp glassy click (4200 Hz + 6100 Hz short click).
  - **Hole Drop / Score Chime:** Wooden cup drop + pleasant warm 1970s marimba-like note (higher pitch for higher score!).
  - **Special J350 Square / Triangle Fanfare** & **Match Complete Fanfare**.
  - Mute toggle button (`M` / speaker icon in header), persisted in `localStorage`.

---

## 8. Local High Scores (`localStorage`)
- Key: `fortuna-highscores-v1` (JSON serialized, per board, top 8 entries per board).
- Stores: `{ board_id, score, player_name, date_label }`.
- Accessible from the Title screen (**High Scores**) and the top HUD bar (**Scores** icon), cleanly displayed in a scrollable modal card with board filter tabs.

---

## 9. UI, Layout & Release Quality Gate Requirements
- **Yearly Labs Chrome:** `web/index.html` follows the exact Yearly Labs light & dark CSS custom properties (`prefers-color-scheme: light` and `dark`), safe-area insets, loading card with **Preview** pill, `v__VERSION__ · __SHA__` badge, WebGL fallback error message, and accessibility DOM sync (`#a11y-controls`, `#live`).
- **Phone Portrait (360×780, 412×915):**
  - Compact single-row top HUD bar (≤ 52 px height): **Board / Turn badge** (left), **Score & Balls Left (e.g. `125 · 7/10`)** (center), **Menu / Help / Mute** icons (right, all ≥ 44×44 px touch targets).
  - Tilted 3D Fortuna board fills ~82%+ of the viewport height, centered cleanly with the right-hand shooter ramp comfortably in thumb reach!
  - Bottom compact status strip or subtle floating toast for last score (`+150!`, `Triangle: +1 ball!`) without obscuring the board.
- **Phone Landscape (844×390):**
  - Board centered-left or centered with HUD cleanly docked to the left side rail so the full board length is clearly visible without crowding or clipping.
- **Tablet (820×1180) & Desktop (1440×900):**
  - Spacious retro tabletop presentation with a subtle left/right side panel showing current players, scores, ball tray count, board name, and power gauge, while keeping the 3D board the hero!
- **Light & Dark Mode:**
  - Light mode: warm sunlit birch tabletop backdrop (Yearly Labs light palette accents for HUD cards).
  - Dark mode: warm evening walnut/slate tabletop backdrop (Yearly Labs dark palette accents for HUD cards, high-contrast crisp labels).
- **Version Badge:** Visible on Title screen and in Help modal (`v0.1.0 · Preview · <sha>`).
- **Debug Hooks (`?debug=1`):**
  - `window.__fortuna_debug = { shoot(power), setBoard(idx), setMode(players, aiMask), setSeed(s), fastForward(ticks), clearScores(), getState() }` for deterministic Playwright E2E testing!

---

## 10. Acceptance Tests
1. **WASM Build & Budget:** `./scripts/build-web.sh` succeeds cleanly and produces `site/fortuna.wasm` with gzip size **≤ 266,240 bytes (260 KiB)**.
2. **Rust Unit Tests:** `cargo test` passes physics tests (tilt gravity acceleration, arch containment, nail collision energy conservation `e < 1`, hole capture, nail pen scoring, J350 Square +5/+50 and Triangle touch/stay rules, all 4 board definitions valid & non-overlapping).
3. **Playwright E2E & Screenshot Matrix:**
   - First-five-minutes flow: load app -> select board -> start solo game -> shoot marble via swipe & keyboard -> score updates -> open Help (`H`) -> open High Scores -> reload and verify high score persists -> zero console errors, zero page errors, no dead buttons, no horizontal overflow.
   - Screenshots captured & inspected in **light** and **dark** across:
     - Phone portrait `360×780` & `412×915` (with touch)
     - Phone landscape `844×390`
     - Tablet `820×1180`
     - Desktop `1440×900`
