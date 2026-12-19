import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium } = require("/workspace/saaristo/tests/e2e/node_modules/playwright");

const SITE_DIR = process.env.FORTUNA_SITE_DIR || "/workspace/fortuna/site";
const SHOTS_DIR = process.env.FORTUNA_SHOTS_DIR || "/workspace/fortuna/shots-010";
const LIVE_URL = process.env.FORTUNA_LIVE_URL || "";

fs.mkdirSync(SHOTS_DIR, { recursive: true });

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".css": "text/css; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
};

function startServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || "/").split("?")[0];
      const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
      const filePath = path.join(SITE_DIR, rel);
      if (!fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
        res.writeHead(404);
        res.end("Not found");
        return;
      }
      const ext = path.extname(filePath);
      res.writeHead(200, { "Content-Type": MIME[ext] || "application/octet-stream" });
      fs.createReadStream(filePath).pipe(res);
    });
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({ server, url: `http://127.0.0.1:${addr.port}/` });
    });
  });
}

async function waitReady(page) {
  await page.waitForFunction(() => {
    const el = document.getElementById("load");
    return el && (el.classList.contains("done") || getComputedStyle(el).display === "none");
  }, { timeout: 25000 });
  await page.waitForTimeout(450);
}

async function checkLayout(page, label) {
  const metrics = await page.evaluate(() => ({
    innerW: window.innerWidth,
    innerH: window.innerHeight,
    scrollW: document.documentElement.scrollWidth,
    scrollH: document.documentElement.scrollHeight,
    a11yButtons: document.querySelectorAll("#a11y-controls button").length,
    screen: document.getElementById("a11y-controls")?.dataset?.screen || "",
  }));
  if (metrics.scrollW > metrics.innerW + 1) {
    throw new Error(`[${label}] Horizontal overflow: scrollW=${metrics.scrollW} > innerW=${metrics.innerW}`);
  }
  return metrics;
}

async function getState(page) {
  return page.evaluate(() => {
    if (!window.__fortuna_debug || typeof window.__fortuna_debug.getState !== "function") return null;
    try { const v = window.__fortuna_debug.getState(); return typeof v === "string" ? JSON.parse(v) : v; } catch { return null; }
  });
}

async function run() {
  let server = null;
  let baseUrl = LIVE_URL;
  if (!baseUrl) {
    const srv = await startServer();
    server = srv.server;
    baseUrl = srv.url;
  }
  const debugUrl = baseUrl + (baseUrl.includes("?") ? "&debug=1" : "?debug=1");

  const browser = await chromium.launch({
    headless: true,
    args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-webgl", "--ignore-gpu-blocklist"],
  });

  const errors = [];
  const results = [];

  try {
    // 1. First-five-minutes functional E2E test on phone (412x915, touch, light)
    {
      const ctx = await browser.newContext({
        viewport: { width: 412, height: 915 },
        hasTouch: true,
        isMobile: true,
        colorScheme: "light",
      });
      const page = await ctx.newPage();
      page.on("console", (m) => { if (m.type() === "error") errors.push(`[phone-e2e console] ${m.text()}`); });
      page.on("pageerror", (e) => errors.push(`[phone-e2e pageerror] ${e.message}`));

      await page.goto(debugUrl, { waitUntil: "domcontentloaded" });
      await waitReady(page);
      const mTitle = await checkLayout(page, "phone-412-light-title");
      await page.screenshot({ path: path.join(SHOTS_DIR, "phone-412-light-title.png") });

      // Start solo game on Classic J350
      await page.evaluate(() => {
        window.__fortuna_debug.clearScores();
        window.__fortuna_debug.setBoard(0);
        window.__fortuna_debug.startGame();
      });
      await page.waitForTimeout(350);
      const s0 = await getState(page);
      // Shoot 3 balls with varied powers so marbles populate the board
      for (const p of [0.58, 0.72, 0.48]) {
        await page.evaluate((pwr) => {
          window.__fortuna_debug.shoot(pwr);
          window.__fortuna_debug.fastForward(900);
        }, p);
        await page.waitForTimeout(180);
      }
      const sAfter = await getState(page);
      await page.screenshot({ path: path.join(SHOTS_DIR, "phone-412-light-j350.png") });

      // Open Help modal
      await page.evaluate(() => window.__fortuna_debug.openHelp());
      await page.waitForTimeout(250);
      await page.screenshot({ path: path.join(SHOTS_DIR, "phone-412-light-help.png") });
      await page.evaluate(() => window.__fortuna_debug.closeModal());
      await page.waitForTimeout(200);

      // Switch to Vintage 150 (Lusto) and shoot 3 balls
      await page.evaluate(() => {
        window.__fortuna_debug.setBoard(1);
        window.__fortuna_debug.startGame();
      });
      await page.waitForTimeout(250);
      for (const p of [0.64, 0.52, 0.78]) {
        await page.evaluate((pwr) => {
          window.__fortuna_debug.shoot(pwr);
          window.__fortuna_debug.fastForward(900);
        }, p);
        await page.waitForTimeout(150);
      }
      await page.screenshot({ path: path.join(SHOTS_DIR, "phone-412-light-lusto.png") });

      // Finish remaining balls to trigger high-score save and verify reload persistence
      for (let i = 0; i < 8; i++) {
        await page.evaluate((pwr) => {
          window.__fortuna_debug.shoot(pwr);
          window.__fortuna_debug.fastForward(1100);
        }, 0.50 + (i % 4) * 0.11);
        await page.waitForTimeout(80);
      }
      const savedBeforeReload = await page.evaluate(() => localStorage.getItem("fortuna-highscores-v1"));
      await page.reload({ waitUntil: "domcontentloaded" });
      await waitReady(page);
      const savedAfterReload = await page.evaluate(() => localStorage.getItem("fortuna-highscores-v1"));
      results.push({
        test: "first-5-min-phone",
        titleMetrics: mTitle,
        ballsBefore: s0?.balls_left,
        ballsAfter: sAfter?.balls_left,
        scoreAfter: sAfter?.score,
        highScoresPersisted: Boolean(savedBeforeReload && savedBeforeReload === savedAfterReload),
      });
      await ctx.close();
    }

    // 2. Full Screenshot Matrix across viewports in Light & Dark
    const matrix = [
      { name: "phone-360", w: 360, h: 780, touch: true, mobile: true },
      { name: "phone-412", w: 412, h: 915, touch: true, mobile: true },
      { name: "phone-land", w: 844, h: 390, touch: true, mobile: true },
      { name: "tablet-820", w: 820, h: 1180, touch: true, mobile: true },
      { name: "desktop-1440", w: 1440, h: 900, touch: false, mobile: false },
    ];

    for (const vp of matrix) {
      for (const scheme of ["light", "dark"]) {
        const label = `${vp.name}-${scheme}`;
        const ctx = await browser.newContext({
          viewport: { width: vp.w, height: vp.h },
          hasTouch: vp.touch,
          isMobile: vp.mobile,
          colorScheme: scheme,
        });
        const page = await ctx.newPage();
        page.on("console", (m) => { if (m.type() === "error") errors.push(`[${label} console] ${m.text()}`); });
        page.on("pageerror", (e) => errors.push(`[${label} pageerror] ${e.message}`));

        await page.goto(debugUrl, { waitUntil: "domcontentloaded" });
        await waitReady(page);
        await checkLayout(page, label + "-title");
        if (vp.name === "desktop-1440" || (vp.name === "phone-412" && scheme === "dark")) {
          await page.screenshot({ path: path.join(SHOTS_DIR, `${label}-title.png`) });
        }

        // Gameplay shot on Classic J350 with 3 marbles on board
        await page.evaluate(() => {
          window.__fortuna_debug.setBoard(0);
          window.__fortuna_debug.startGame();
        });
        await page.waitForTimeout(220);
        for (const p of [0.60, 0.74, 0.49]) {
          await page.evaluate((pwr) => {
            window.__fortuna_debug.shoot(pwr);
            window.__fortuna_debug.fastForward(850);
          }, p);
          await page.waitForTimeout(80);
        }
        // Mid-pull power bar (no percentage text anywhere): hold 70% and assert the bar state
        await page.evaluate(() => window.__fortuna_debug.fastForward(2400));
        await page.evaluate(() => window.__fortuna_debug.holdPower(0.7));
        await page.waitForTimeout(250);
        const stPull = await getState(page);
        if (!stPull || Math.abs(stPull.power_fill - 0.7) > 0.01) {
          throw new Error('[' + label + '] power bar fill expected 0.7, got ' + (stPull && stPull.power_fill));
        }
        const pctText = await page.evaluate(() => /\d+\s*%/.test(document.body.innerText || ''));
        if (pctText) throw new Error('[' + label + '] percentage text found in DOM');
        await page.screenshot({ path: path.join(SHOTS_DIR, label + '-pull.png') });
        await page.evaluate(() => window.__fortuna_debug.holdPower(0));
        await page.waitForTimeout(100);
        const mPlay = await checkLayout(page, label + "-play");
        await page.screenshot({ path: path.join(SHOTS_DIR, `${label}-play.png`) });

        // Also capture Vintage 150 (Lusto) on desktop dark
        if (vp.name === "desktop-1440" && scheme === "dark") {
          await page.evaluate(() => {
            window.__fortuna_debug.setBoard(1);
            window.__fortuna_debug.startGame();
          });
          await page.waitForTimeout(200);
          for (const p of [0.62, 0.50, 0.76]) {
            await page.evaluate((pwr) => {
              window.__fortuna_debug.shoot(pwr);
              window.__fortuna_debug.fastForward(850);
            }, p);
            await page.waitForTimeout(80);
          }
          await page.screenshot({ path: path.join(SHOTS_DIR, "desktop-1440-dark-lusto.png") });
        }

        results.push({ viewport: label, ok: true, a11yButtons: mPlay.a11yButtons });
        await ctx.close();
      }
    }
  } finally {
    await browser.close();
    if (server) server.close();
  }

  console.log("GATE RESULTS:", JSON.stringify(results, null, 2));
  console.log("ERRORS:", errors.length);
  if (errors.length) {
    for (const e of errors) console.error(e);
    process.exit(1);
  }
}

run().catch((err) => {
  console.error("GATE FAILED:", err);
  process.exit(1);
});
