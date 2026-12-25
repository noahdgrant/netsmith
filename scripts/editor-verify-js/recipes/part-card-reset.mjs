// A part card's solved block on the reset road (switch plan E, #1863): the port of two_boards in the reset language, read
// with NETSMITH_RESET=1. The output capacitor of LdoStage says what it keeps under the 3.3 V across it, the tolerance and
// the voltage rating of the row picked, and the row; the LED's resistor has its row's tolerance. The old road's solved
// block is in `server-fields`.
import { whenIdle } from '../settle.mjs';
export const fixture = 'two_boards_reset';

export async function run({ page, shot, step, expect, section }) {
  await page.setViewportSize({ width: 1600, height: 950 });
  await section('source');
  await page.waitForSelector('.cm-content');
  const lineOf = (text) => page.locator('.cm-line', { hasText: text }).first();
  const hoverToken = async (line, word) => lineOf(line).locator('span', { hasText: word }).first().hover();
  const away = async () => {
    await page.mouse.move(1500, 930);
    await whenIdle(page);
  };
  const cardText = async () => (await page.locator('[data-testid="hover-card"]').innerText()).replace(/\s+/g, ' ');

  step('a capacitor\'s card has what it keeps under its bias, its tolerance, its rating and its row');
  await page.locator('.ft-def', { hasText: 'LdoStage' }).click();
  await whenIdle(page);
  await hoverToken('.output_cap:', 'output_cap');
  await page.waitForSelector('[data-testid="hover-card"][data-kind="part"]');
  await page.waitForFunction(() => document.querySelector('[data-testid="hover-card"]')?.innerText.includes('Solved'));
  let card = await cardText();
  expect(card.includes('7.251 uF .. 12.08 uF'), `the capacitance in use, at least the 4.7 uF asked, with thin spaces (${card.slice(0, 260)})`);
  expect(card.includes('3.135 V .. 3.465 V'), 'the bias, the 3.3 V rail with its 5 %');
  expect(card.includes('+/- 20 %') && card.includes('max voltage 6.3 V') && card.includes('CL10A226MQ8NRNC'), `the tolerance, the rating and the catalog row (${card.slice(0, 400)})`);
  await shot('part-card-capacitor');
  await away();

  step('a resistor\'s card has its row\'s tolerance and its row, and nothing derated');
  await page.locator('.ft-def', { hasText: 'LedBoard' }).click();
  await whenIdle(page);
  await hoverToken('.r1: Resistor', 'r1');
  await page.waitForSelector('[data-testid="hover-card"][data-kind="part"]');
  await page.waitForFunction(() => document.querySelector('[data-testid="hover-card"]')?.innerText.includes('Solved'));
  card = await cardText();
  expect(/\+\/- [\d.]+ %/.test(card) && card.includes('resistor'), `a tolerance and the resistor catalog (${card.slice(0, 300)})`);
  expect(!card.includes('uF'), 'no capacitance');
  await shot('part-card-resistor');
  await away();
}
