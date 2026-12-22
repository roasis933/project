import { defineConfig } from "@playwright/test";

// iPhone 17 の縦画面
const phone = { viewport: { width: 402, height: 874 }, deviceScaleFactor: 3, hasTouch: true, isMobile: true, locale: "ja-JP", timezoneId: "Asia/Tokyo" };

export default defineConfig({
  testDir: ".",
  outputDir: "../test-results",
  use: { baseURL: "http://localhost:4173/" },
  webServer: { command: "node serve.js 4173", url: "http://localhost:4173/", reuseExistingServer: true },
  projects: [
    { name: "iphone", use: { ...phone, browserName: "webkit" } },
    { name: "pc", use: { browserName: "chromium", viewport: { width: 1280, height: 800 }, locale: "ja-JP", timezoneId: "Asia/Tokyo" } },
  ],
});
