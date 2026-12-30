import AxeBuilder from "@axe-core/playwright";
import { test, type Page } from "@playwright/test";
import { assign, button, calls, expect, fits, keys, open, overflow, push, ready, saves, snapshot } from "./app";

const light = async (page: Page, state: unknown = ready) => {
  await open(page, state);
  await button(page, "Light bar").click();
};
const effect = (page: Page, name: string) => page.getByRole("radio", { name, exact: true });
const syncs = async (page: Page) => (await calls(page)).filter((c) => c === "set_clock").length;

test("pages switch and keep the unsaved changes", async ({ page }) => {
  await open(page, ready);
  await assign(page, "F12, F12", "vol+", "Vol+ (volume up)");
  await button(page, "Light bar").click();
  await expect(page.getByRole("heading", { name: "Light bar" })).toBeVisible();
  await expect(button(page, "Light bar")).toHaveAttribute("aria-current", "page");
  await effect(page, "Wave").check();
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
  await button(page, "Keys").click();
  await expect(keys(page)).toHaveCount(99);
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
});

test("the effect last saved and the one not applied yet are marked", async ({ page }) => {
  await light(page);
  await expect(effect(page, "Bright")).toBeChecked();
  await expect(page.locator("label", { hasText: "Bright" }).getByText("Last saved from a PC")).toBeVisible();
  await expect(page.getByText("On the keyboard now")).toHaveCount(0);
  await expect(page.getByText("Apply replaces them")).toBeVisible();
  await effect(page, "Breathe").check();
  await expect(page.locator("label", { hasText: "Breathe" }).getByText("Not applied yet")).toBeVisible();
});

test("Apply sends exactly the lighting changes", async ({ page }) => {
  await light(page);
  await effect(page, "Wave").check();
  await page.getByRole("radio", { name: "Many colours" }).check();
  await page.getByRole("slider", { name: "Brightness" }).fill("5");
  await page.getByRole("slider", { name: "Speed" }).fill("1");
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  expect(await saves(page)).toEqual([
    [
      { layer: 4, position: 0, code: 1 },
      { layer: 4, position: 8, code: 1 },
      { layer: 4, position: 9, code: 5 },
      { layer: 4, position: 10, code: 1 },
    ],
  ]);
  await expect(page.getByText("No unsaved changes")).toBeVisible();
});

test("a new colour is one change", async ({ page }) => {
  await light(page);
  await page.getByLabel("Colour", { exact: true }).fill("#00ff80");
  await expect(page.getByText("1 unsaved change", { exact: true })).toBeVisible();
  await button(page, "Undo").click();
  await expect(page.getByLabel("Colour", { exact: true })).toHaveValue("#ff0000");
});

test("only the controls an effect uses are shown", async ({ page }) => {
  await light(page);
  const colour = page.getByLabel("Colour", { exact: true });
  const many = page.getByRole("radio", { name: "Many colours" });
  const speed = page.getByRole("slider", { name: "Speed" });
  const brightness = page.getByRole("slider", { name: "Brightness" });
  for (const [name, shown] of [
    ["Wave", [1, 1, 1, 1]],
    ["Breathe", [1, 1, 1, 1]],
    ["Cycle", [0, 1, 1, 1]],
    ["Bright", [1, 0, 0, 1]],
    ["Scan", [0, 1, 1, 1]],
    ["Off", [0, 0, 0, 0]],
  ] as const) {
    await effect(page, name).check();
    expect([await colour.count(), await many.count(), await speed.count(), await brightness.count()], name).toEqual(shown);
  }
  await effect(page, "Wave").check();
  await many.check();
  await expect(colour).toHaveCount(0);
});

test("every effect has the same colour choice, off where the keyboard cannot do it", async ({ page }) => {
  await light(page);
  const one = page.getByRole("radio", { name: "One colour" });
  const many = page.getByRole("radio", { name: "Many colours" });
  await effect(page, "Wave").check();
  await many.check();
  for (const [name, can, now] of [
    ["Wave", [true, true], many],
    ["Breathe", [true, true], many],
    ["Cycle", [false, true], many],
    ["Scan", [false, true], many],
  ] as const) {
    await effect(page, name).check();
    expect([await one.isEnabled(), await many.isEnabled()], name).toEqual(can);
    await expect(now, name).toBeChecked();
  }
  await effect(page, "Bright").check();
  await expect(one).toBeChecked();
  await expect(many).toHaveCount(0);
  await expect(page.getByText("The keyboard stores one chosen colour")).toBeVisible();
});

test("a keyboard never lit from a PC does not claim to be", async ({ page }) => {
  await light(page, { ...ready, snapshot: { ...snapshot, lightingSaved: false } });
  await expect(effect(page, "Bright")).toBeChecked();
  await expect(page.getByText("Last saved from a PC")).toHaveCount(0);
  await effect(page, "Wave").check();
  await button(page, "Apply").click();
  await expect(page.locator("label", { hasText: "Wave" }).getByText("Last saved from a PC")).toBeVisible();
});

test("the saved look can be sent again, without the other changes", async ({ page }) => {
  await open(page, ready);
  await assign(page, "F12, F12", "vol+", "Vol+ (volume up)");
  await button(page, "Light bar").click();
  await button(page, "Send again").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  expect(await saves(page)).toEqual([[{ layer: 4, position: 0, code: 4 }]]);
  await expect(page.getByText("1 unsaved change")).toBeVisible();
  // Apply does it for a new look.
  await effect(page, "Wave").check();
  await expect(button(page, "Send again")).toBeDisabled();
  await button(page, "Undo").click();
  await expect(button(page, "Send again")).toBeEnabled();
  await push(page, { ...ready, connection: { state: "disconnected" } });
  await expect(button(page, "Send again")).toBeDisabled();
});

test("cards are described to screen readers", async ({ page }) => {
  await open(page, ready);
  await button(page, "Media keys").click();
  await expect(effect(page, "Hold Fn")).toHaveAccessibleDescription(/^Fn with F7 to F12/);
  await expect(effect(page, "No media keys")).toHaveAccessibleDescription(/without Fn\. On the keyboard now$/);
  await button(page, "Light bar").click();
  await expect(effect(page, "Wave")).toHaveAccessibleDescription("Colour moves along the bar");
  await expect(effect(page, "Bright")).toHaveAccessibleDescription("Steady colour Last saved from a PC");
});

test("Scan says how to get one colour", async ({ page }) => {
  await light(page);
  const tip = page.getByText("A PC can only start it as a rainbow");
  await expect(tip).toHaveCount(0);
  await effect(page, "Scan").check();
  await expect(tip).toBeVisible();
});

test("dragging a slider is one step to undo", async ({ page }) => {
  await light(page);
  const slider = page.getByRole("slider", { name: "Brightness" });
  const box = (await slider.boundingBox())!;
  await page.mouse.move(box.x + 8, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 4, box.y + box.height / 2, { steps: 12 });
  await expect(page.getByText("No unsaved changes")).toBeVisible();
  await page.mouse.up();
  await expect(slider).toHaveValue("5");
  await button(page, "Undo").click();
  await expect(slider).toHaveValue("1");
  await expect(button(page, "Undo")).toBeDisabled();
});

test("both pages wait for their data", async ({ page }) => {
  await light(page, { ...ready, snapshot: { ...snapshot, lighting: null, settings: null } });
  await expect(page.getByText("Reading the keyboard...")).toBeVisible();
  await button(page, "Settings").click();
  await expect(page.getByText("Reading the keyboard...")).toBeVisible();
  await push(page, ready);
  await expect(page.getByRole("radio", { name: "5 minutes" })).toBeChecked();
});

test("the light bar's tips are inside its box, for every effect", async ({ page }) => {
  await light(page);
  for (const name of ["Wave", "Scan", "Off"]) {
    await effect(page, name).check();
    await expect(page.locator("main .rows")).toContainText("Changes made with the keyboard's own keys");
    await expect(page.locator("main .hint")).toHaveCount(name === "Scan" ? 2 : 1);
    await expect(page.locator("main .rows .hint")).toHaveCount(name === "Scan" ? 2 : 1);
  }
});

test("the sleep time says it does nothing on the cable", async ({ page }) => {
  await light(page);
  await button(page, "Settings").click();
  await expect(page.getByRole("radiogroup", { name: "Sleep after" })).toHaveAccessibleDescription(/not on the cable/);
});

test("pages that were not read say so when nothing is being read", async ({ page }) => {
  await light(page, { connection: { state: "disconnected" }, snapshot: { ...snapshot, lighting: null, settings: null } });
  await expect(page.getByText("Not read yet")).toBeVisible();
  await expect(page.getByText("Reading the keyboard...")).toHaveCount(0);
});

test("other firmware can be looked at but not changed", async ({ page }) => {
  await light(page, { ...ready, snapshot: { ...snapshot, writable: false } });
  await expect(effect(page, "Wave")).toBeDisabled();
  await button(page, "Settings").click();
  await expect(page.getByRole("radio", { name: "1 minute" })).toBeDisabled();
  await expect(button(page, "Set to this PC's time")).toBeDisabled();
});

test("settings are saved with Apply", async ({ page }) => {
  await open(page, ready);
  await button(page, "Settings").click();
  await page.getByRole("radio", { name: "10 minutes" }).check();
  await page.getByRole("radio", { name: "12 hours" }).check();
  await page.getByRole("radio", { name: "Day/month" }).check();
  await button(page, "Apply").click();
  await expect(page.getByText("Saved to the keyboard")).toBeVisible();
  expect(await saves(page)).toEqual([
    [
      { layer: 5, position: 6, code: 3 },
      { layer: 5, position: 9, code: 1 },
      { layer: 5, position: 10, code: 1 },
    ],
  ]);
});

test("the clock is set at once, without Apply", async ({ page }) => {
  await open(page, ready);
  await button(page, "Settings").click();
  await button(page, "Set to this PC's time").click();
  await expect(page.getByText("Clock set", { exact: true })).toBeVisible();
  expect([await syncs(page), (await saves(page)).length]).toEqual([1, 0]);
});

test("a clock that cannot be set says why", async ({ page }) => {
  await open(page, ready, 0, { set_clock: { error: "The keyboard did not accept the time." } });
  await button(page, "Settings").click();
  await button(page, "Set to this PC's time").click();
  await expect(page.getByRole("alert")).toContainText("did not accept the time");
});

test("the light bar works by keyboard alone", async ({ page }) => {
  await open(page, ready);
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(button(page, "Light bar")).toBeFocused();
  await page.keyboard.press("Enter");
  await effect(page, "Bright").focus();
  await page.keyboard.press("ArrowLeft");
  await expect(effect(page, "Cycle")).toBeChecked();
  await page.getByRole("slider", { name: "Brightness" }).focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByText("2 unsaved changes")).toBeVisible();
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`light bar and settings fit and read well in ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: 1100, height: 720 });
    await light(page);
    await effect(page, "Wave").check();
    for (const name of ["Light bar", "Settings"]) {
      await button(page, name).click();
      expect(await overflow(page)).toEqual(fits);
      expect(await page.locator("main").evaluate((m) => m.scrollHeight - m.clientHeight)).toBe(0);
      expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
      await page.screenshot({ path: `test-results/${name.replace(" ", "-")}-${colorScheme}.png` });
    }
  });
}
