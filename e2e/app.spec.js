import { expect, test } from "@playwright/test";

const top = ".card:not(.out-l):not(.out-r):not(.out-u)";
const events = (page) => page.evaluate(async () => JSON.parse(await em.load()));

async function open(page) {
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("./");
  await expect(page.locator(".card").first()).toBeVisible();
  return errors;
}
const reveal = async (page) => {
  await page.locator(`${top} .hit`).first().click();
  await expect(page.locator(".card.revealed .rates").first()).toBeVisible();
  await page.waitForTimeout(400); // 答えが見えてから少しの間は、評価を受け付けない
};
const closeFinale = async (page) => {
  if (!(await page.locator(".finale").count())) return;
  await page.waitForTimeout(650);
  await page.locator(".finale").click();
};
const rate = (page, n) => page.locator(`${top}.revealed .rate`).nth(n).click();
const count = (page) => page.locator(".tray b");

test("問い→答え→自己評価→次の問い、が回り、履歴が残る", async ({ page }) => {
  const errors = await open(page);
  const first = await page.locator(".card .q").first().textContent();
  await expect(page.locator(".card.revealed")).toHaveCount(0);
  await reveal(page);
  await rate(page, 2);
  await expect(page.locator(".card")).toHaveCount(1);
  await expect(page.locator(".card .q")).not.toHaveText(first);
  await expect(count(page)).toHaveText("1");
  await expect.poll(async () => (await events(page)).length).toBe(1);

  await page.reload();
  await expect(count(page)).toHaveText("1");
  expect(errors).toEqual([]);
});

test("連打しても1枚につき1回答だけ記録される", async ({ page }) => {
  await open(page);
  for (let i = 0; i < 12; i++) {
    await reveal(page);
    await rate(page, 2);
    await closeFinale(page);
  }
  await expect.poll(async () => (await events(page)).length).toBe(12);
});

test("取り消すと答えの面に戻り、履歴からも消える", async ({ page }) => {
  await open(page);
  await reveal(page);
  const term = await page.locator(".card.revealed h2").textContent();
  await rate(page, 0);
  await page.getByRole("button", { name: "直前の評価を取り消す" }).click();
  await expect(page.locator(`${top}.revealed h2`)).toHaveText(term);
  await expect(count(page)).toHaveText("0");
  await expect.poll(async () => (await events(page)).length).toBe(0);
  await rate(page, 2);
  await expect.poll(async () => (await events(page)).map((e) => e.g)).toEqual([2]);
});

test("横に払うと評価になる。小さな動きでは戻る", async ({ page }) => {
  await open(page);
  await reveal(page);
  const swipe = async (dx) => {
    const { width } = page.viewportSize();
    await page.mouse.move(width / 2, 400);
    await page.mouse.down();
    for (let i = 1; i <= 8; i++) {
      await page.mouse.move(width / 2 + (dx * i) / 8, 400);
      await page.waitForTimeout(16);
    }
    await page.mouse.up();
  };
  await page.waitForTimeout(500);
  await swipe(24);
  await page.waitForTimeout(300);
  expect(await events(page)).toHaveLength(0);
  await swipe(-150);
  await expect.poll(async () => (await events(page)).map((e) => e.g)).toEqual([0]);
});

// マウスでは、ブラウザが指の動きを縦横のスクロールとして奪う問題が見えない。本物のタッチを送って確かめる。
test("指で払うと評価になり、縦のスクロールも残る", async ({ browser, browserName, baseURL }) => {
  test.skip(browserName !== "chromium", "タッチの列を送れるのは Chromium だけ");
  const context = await browser.newContext({ baseURL, viewport: { width: 402, height: 640 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const cdp = await context.newCDPSession(page);
  const drag = async ([x, y], [dx, dy]) => {
    const send = (type, touchPoints) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints });
    await send("touchStart", [{ x, y }]);
    for (let i = 1; i <= 8; i++) {
      await send("touchMove", [{ x: x + (dx * i) / 8, y: y + (dy * i) / 8 }]);
      await page.waitForTimeout(12);
    }
    await send("touchEnd", []);
    await page.waitForTimeout(500);
  };
  const grades = async () => (await events(page)).map((e) => e.g);
  await open(page);
  await reveal(page);
  await page.locator(`${top}.revealed .more`).click();
  await page.waitForTimeout(500);
  const body = page.locator(`${top}.revealed .body`);
  await body.evaluate((b) => b.scrollTo(0, 0));
  await drag([200, 400], [0, -120]);
  expect(await body.evaluate((b) => b.scrollTop)).toBeGreaterThan(40);
  expect(await grades()).toEqual([]);
  await drag([200, 400], [150, -40]); // 長い本文の上で、少し斜めに
  await expect.poll(grades).toEqual([2]);
  await reveal(page);
  await drag([330, 560], [-150, -30]); // 評価ボタンの上から
  await expect.poll(grades).toEqual([2, 0]);
  await drag([200, 400], [120, 0]); // 問いの面では、答えが開くだけ
  await expect(page.locator(`${top}.revealed .rates`)).toBeVisible();
  expect(await grades()).toEqual([2, 0]);
  await context.close();
});

test("伏せられた関連を選ぶと、次の問題になる", async ({ page }) => {
  await open(page);
  // 関連のあるカードに当たるまで進む
  for (;;) {
    await reveal(page);
    if (await page.locator(`${top}.revealed .chip:not(.seen)`).count()) break;
    await rate(page, 2);
    await closeFinale(page);
    await page.waitForTimeout(500);
  }
  const chip = page.locator(`${top}.revealed .chip:not(.seen)`).first();
  await expect(chip).toContainText("？？？");
  await chip.click();
  await expect(chip).toContainText("次に出題します");
  await rate(page, 2);
  await closeFinale(page);
  await page.waitForTimeout(500);
  await reveal(page);
  // 選んだ先では、いま評価した概念が発見済みの関連として見える
  await expect(page.locator(`${top}.revealed .chip.seen`).first()).toBeVisible();
});

test("日を空けた想起で紋が塗られ、体系が揃うと一望できる", async ({ page }) => {
  await open(page);
  const { concepts } = await page.evaluate(() => fetch("content.v1.json").then((r) => r.json()));
  // 小さな体系 small-bets（PoC / MVP）だけを残し、他は今日回答済みにする
  const now = Date.now();
  const log = concepts
    .filter((c) => c.id !== "mvp")
    .map((c) => ({ k: c.id, t: c.id === "poc" ? now - 10 * 864e5 : now, c: c.id, rev: c.rev ?? 1, g: 2, ms: 1 }));
  await page.evaluate((e) => em.put(JSON.stringify(e)), log);
  await page.reload();
  let finale = false;
  for (let i = 0; i < 2; i++) {
    await reveal(page);
    const term = await page.locator(`${top}.revealed h2`).textContent();
    await rate(page, 2);
    if (term === "PoC") await expect(page.locator(".banner")).toHaveText("10日ぶりに思い出せた");
    await page.waitForTimeout(900);
    if (await page.locator(".finale").count()) {
      finale = true;
      await expect(page.locator(".finale h2")).toHaveText("小さく確かめる");
      await closeFinale(page);
    }
  }
  expect(finale).toBe(true);
  await expect(page.locator(".rest")).toBeVisible();
  // 開き直しても、終わりの画面が出る
  await page.reload();
  await expect(page.locator(".rest")).toBeVisible();
  await page.getByRole("button", { name: "先取りして続ける" }).click();
  await expect(page.locator(".card")).toHaveCount(1);
});

test("地図と記録が開く。書き出した履歴は重複せずに戻せる", async ({ page, hasTouch }) => {
  await open(page);
  await reveal(page);
  await rate(page, 1);
  await page.getByRole("button", { name: "地図を開く" }).click();
  await expect(page.locator(".score")).toContainText("1発見");
  // 最初の発見は地図の中央に来る。触れると詳細が開く
  await page.waitForTimeout(900);
  const { width, height } = page.viewportSize();
  if (hasTouch) await page.touchscreen.tap(width / 2, height / 2);
  else await page.mouse.click(width / 2, height / 2);
  await page.waitForTimeout(400);
  await expect(page.locator(".drawer h2")).toBeVisible();
  await expect(page.locator(".drawer .status")).toContainText("次の復習は1日後");
  await page.screenshot({ path: `shots/peek-${width}.png` });
  await page.getByRole("button", { name: "閉じる" }).click();
  await page.getByRole("button", { name: "記録と設定" }).click();
  const [file] = await Promise.all([page.waitForEvent("download"), page.getByText("履歴を書き出す").click()]);
  const [chooser] = await Promise.all([page.waitForEvent("filechooser"), page.getByText("履歴を読み込む").click()]);
  await chooser.setFiles(await file.path());
  await expect(page.locator(".error")).toHaveText("0件の回答を読み込みました");
  expect(await events(page)).toHaveLength(1);
});

test("答えを開いた勢いの連打では、評価が付かない", async ({ page }) => {
  await open(page);
  const { width, height } = page.viewportSize();
  const at = await page.evaluate(() => innerHeight - 58 - 40);
  await page.mouse.click(width / 2, Math.min(at, height));
  await page.waitForTimeout(60);
  await page.mouse.click(width / 2, Math.min(at, height));
  await page.waitForTimeout(600);
  await expect(page.locator(`${top}.revealed`)).toHaveCount(1);
  expect(await events(page)).toHaveLength(0);
});

test("使いどころを開いても、カードは動かず用語が見えている", async ({ page }) => {
  await open(page);
  await reveal(page);
  await page.locator(`${top}.revealed .more`).click();
  await page.waitForTimeout(600);
  await expect(page.locator(`${top}.revealed dl`)).toBeInViewport();
  await expect(page.locator(`${top}.revealed h2 span`)).toBeInViewport();
  // 最後の行まで評価ボタンに隠れない
  const gap = await page.locator(`${top}.revealed`).evaluate((e) => {
    const y = (s, k) => e.querySelector(s).getBoundingClientRect()[k];
    return y(".rates", "top") - y("dl", "bottom");
  });
  expect(gap).toBeGreaterThanOrEqual(0);
  expect(await page.locator(`${top}.revealed`).evaluate((e) => e.scrollTop)).toBe(0);
});

test("知らない語ばかりでも、新しい語へ進む", async ({ page }) => {
  test.slow();
  await open(page);
  for (let i = 0; i < 18; i++) {
    await reveal(page);
    await rate(page, 0);
    await closeFinale(page);
    await page.waitForTimeout(100);
  }
  expect(Number(await count(page).textContent())).toBeGreaterThanOrEqual(12);
});

test("キーボードだけで回せる", async ({ page, isMobile }) => {
  test.skip(isMobile, "PCのみ");
  await open(page);
  await page.keyboard.press("Space");
  await expect(page.locator(".card.revealed")).toHaveCount(1);
  await page.waitForTimeout(400);
  await page.keyboard.press("3");
  await expect(count(page)).toHaveText("1");
  await page.keyboard.press("z");
  await expect(count(page)).toHaveText("0");
  // Tab で評価まで届き、Enter で押せる
  await expect(page.locator(`${top}.revealed h2`)).toBeFocused();
  await page.locator(`${top}.revealed .rate input`).first().focus();
  await page.keyboard.press("Tab");
  await expect(page.locator(`${top}.revealed .rate input`).nth(1)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(count(page)).toHaveText("1");
});

test("一度開けば、通信がなくても起動する", async ({ page, context, browserName }) => {
  test.skip(browserName !== "chromium", "PlaywrightのWebKitはオフライン時のService Workerを再現できない");
  await page.goto("./?sw");
  await page.evaluate(async () => {
    await navigator.serviceWorker.register("sw.js");
    await navigator.serviceWorker.ready;
  });
  await context.setOffline(true);
  await page.goto("./");
  await expect(page.locator(".card").first()).toBeVisible();
});

test("読み込み直しても、解きかけの問題と選んだ次の問題が残る", async ({ page }) => {
  await open(page);
  const q = await page.locator(".card .q").first().textContent();
  await page.reload();
  await expect(page.locator(".card .q").first()).toHaveText(q);
  await reveal(page);
  const chip = page.locator(`${top}.revealed .chip:not(.seen)`).first();
  if (await chip.count()) await chip.click();
  await expect(page.locator(".card")).toHaveCount(2);
  const next = await page.locator(".card .q").nth(1).textContent();
  const wished = await chip.count();
  await page.reload();
  await expect(page.locator(`${top}.revealed`)).toHaveCount(1);
  if (wished) await expect(page.locator(".card .q").nth(1)).toHaveText(next);
  expect(await events(page)).toHaveLength(0);
});

test("きょう復習に出る用語は、関連でも名前を伏せる", async ({ page }) => {
  await open(page);
  const { concepts } = await page.evaluate(() => fetch("content.v1.json").then((r) => r.json()));
  const old = Date.now() - 60 * 864e5;
  await page.evaluate((e) => em.put(JSON.stringify(e)), concepts.map((c) => ({ k: c.id, t: old, c: c.id, rev: c.rev ?? 1, g: 2, ms: 1 })));
  await page.reload();
  for (let i = 0; i < 6; i++) {
    await reveal(page);
    // 見えてよいのは、きょう答え終えた用語だけ
    const shown = await page.locator(`${top}.revealed .chip.seen b`).allTextContents();
    const done = (await events(page)).filter((e) => e.t > old).map((e) => concepts.find((c) => c.id === e.c).term);
    for (const s of shown) expect(done).toContain(s);
    await rate(page, 2);
    await closeFinale(page);
    await page.waitForTimeout(450);
  }
});

test("面を閉じたあとの Space は、押したボタンではなく問題に効く", async ({ page, isMobile }) => {
  test.skip(isMobile, "PCのみ");
  await open(page);
  await page.getByRole("button", { name: "記録と設定" }).click();
  await expect(page.locator(".drawer .grip")).toBeFocused();
  await page.keyboard.press("Tab");
  expect(await page.evaluate(() => !!document.activeElement.closest(".drawer"))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(page.locator(".drawer")).toHaveCount(0);
  await page.keyboard.press("Space");
  await expect(page.locator(".drawer")).toHaveCount(0);
  await expect(page.locator(".card.revealed")).toHaveCount(1);
});
