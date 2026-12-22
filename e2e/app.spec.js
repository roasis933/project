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
    const finale = page.locator(".finale");
    await page.waitForTimeout(30);
    if (await finale.count()) await finale.click();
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

test("伏せられた関連を選ぶと、次の問題になる", async ({ page }) => {
  await open(page);
  // 関連のあるカードに当たるまで進む
  for (;;) {
    await reveal(page);
    if (await page.locator(`${top}.revealed .chip:not(.seen)`).count()) break;
    await rate(page, 2);
    await page.waitForTimeout(500);
  }
  const chip = page.locator(`${top}.revealed .chip:not(.seen)`).first();
  await expect(chip).toContainText("？？？");
  await chip.click();
  await expect(chip).toContainText("次に出題します");
  await rate(page, 2);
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
      await page.locator(".finale").click();
    }
  }
  expect(finale).toBe(true);
  await expect(page.locator(".rest")).toBeVisible();
  await page.getByRole("button", { name: "先取りして続ける" }).click();
  await expect(page.locator(".card")).toHaveCount(1);
});

test("地図と記録が開く。書き出した履歴は重複せずに戻せる", async ({ page }) => {
  await open(page);
  await reveal(page);
  await rate(page, 1);
  await page.getByRole("button", { name: "地図を開く" }).click();
  await expect(page.locator(".score")).toContainText("1発見");
  // 最初の発見は地図の中央に来る。触れると詳細が開く
  await page.waitForTimeout(900);
  const { width, height } = page.viewportSize();
  await page.mouse.click(width / 2, height / 2);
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

test("キーボードだけで回せる", async ({ page, isMobile }) => {
  test.skip(isMobile, "PCのみ");
  await open(page);
  await page.keyboard.press("Space");
  await expect(page.locator(".card.revealed")).toHaveCount(1);
  await page.keyboard.press("3");
  await expect(count(page)).toHaveText("1");
  await page.keyboard.press("z");
  await expect(count(page)).toHaveText("0");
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
