// The source view on the reset road (switch plan E): the port of two_boards in the reset language, read with
// NETSMITH_RESET=1. The tree lists its definitions and the new std; Ctrl+click on a type goes to its definition
// in the new std; the hover card of a type has its signature, its doc comment and its file; the outline lists
// the definitions and what they declare; a mistake typed into the text is the new checker's problem.
import { whenIdle } from '../settle.mjs';
export const fixture = 'two_boards_reset';

export async function run({ page, shot, step, expect, section }) {
  await page.setViewportSize({ width: 1600, height: 950 });
  await section('source');
  await page.waitForSelector('.cm-content');
  const lineOf = (text) => page.locator('.cm-line', { hasText: text }).first();
  const away = async () => {
    await page.mouse.move(1500, 930);
    await whenIdle(page);
  };

  step('the tree lists the definitions of the file, read by the new parser');
  for (const name of ['LdoStage', 'PowerBoard', 'LedBoard', 'TwoBoards']) {
    await page.waitForSelector(`.ft-def:has-text("${name}")`);
  }
  expect(true, 'LdoStage, PowerBoard, LedBoard and TwoBoards');

  step('Ctrl+click a type: go to its definition in the new std');
  await page.locator('.ft-def', { hasText: 'LedBoard' }).click();
  await whenIdle(page);
  await lineOf('.r1: Resistor').locator('span', { hasText: 'Resistor' }).first().click({ modifiers: ['Control'] });
  await page.waitForSelector('.tab.active:has-text("passive.nsm")');
  await page.waitForFunction(() => document.querySelector('.cm-activeLine')?.textContent.includes('generic Resistor'));
  expect(true, 'the editor at `generic Resistor` in std/parts/passive.nsm');
  await shot('definition');

  step('hover a type of std: its signature, its doc comment and its file');
  await page.locator('.tab', { hasText: 'main.nsm' }).click();
  await page.locator('.ft-def', { hasText: 'PowerBoard' }).click();
  await whenIdle(page);
  await lineOf('.input: Rail').locator('span', { hasText: 'Rail' }).first().hover();
  await page.waitForSelector('[data-testid="hover-card"][data-kind="definition"]');
  // The file list gives the card at once; the signature and the doc comment come with the server's answer.
  await page.waitForFunction(() => /power rail/i.test(document.querySelector('[data-testid="hover-card"]')?.innerText ?? ''));
  const card = await page.locator('[data-testid="hover-card"]').innerText();
  expect(card.includes('interface Rail { .pos: Pin') && card.includes('std/sources.nsm') && /power rail/i.test(card), `signature, doc and file (${card.replace(/\s+/g, ' ').slice(0, 160)})`);
  await shot('hover');
  await away();

  step('the outline lists the definitions and what they declare; a click puts the cursor there');
  await page.waitForSelector('.ol-row[data-name="stage"]');
  await page.locator('.ol-row[data-name="stage"]').click();
  await page.waitForFunction(() => document.querySelector('.cm-activeLine')?.textContent.includes('.stage: LdoStage'));
  expect((await page.locator('.ol-row.active').getAttribute('data-name')) === 'stage', 'its entry is marked');
  const kinds = await page.locator('.ol-row.def').evaluateAll((els) => els.map((e) => e.dataset.kind));
  expect(['module', 'board', 'system'].every((k) => kinds.includes(k)), `a row for each kind of definition (${kinds.join(', ')})`);
  await shot('outline');

  step('type an unknown type into the LED board: the new checker says so, on the line');
  await page.locator('.ft-def', { hasText: 'LedBoard' }).click();
  await lineOf('.r1: Resistor').click();
  await page.keyboard.press('Home');
  await page.keyboard.type('.oops: Missing\n    ');
  await page.waitForSelector('.cm-lintRange-error');
  await page.keyboard.press('Control+j');
  await page.waitForSelector('.dock .problem.error');
  const problems = await page.locator('.dock .problem.error').allInnerTexts();
  expect(problems.some((p) => p.includes('Missing')), `the checker's message names the type (${problems.join(' | ').replace(/\s+/g, ' ').slice(0, 160)})`);
  await shot('mistake');
  for (let i = 0; i < 20; i++) await page.keyboard.press('Control+z');
  await page.waitForFunction(() => !document.querySelector('.cm-lintRange-error'));
  expect(true, 'undone, the squiggle goes');
}
