// The swap on the reset road (switch plan E, #1864): the port of led in the reset language, with its lock, read with
// NETSMITH_RESET=1. The resistor's pick is 330 ohm; Swap lists the three rows nearest it that the board's filters also
// leave, each solved again in its place with every other choice kept, and the line of the lock each would write. Use this
// holds the row in the pick lock and leaves the source alone; the page takes the new analysis, and the line has the new
// part. At the end the lock is put back. The old road's swap, which writes a value into the source, is `bom-swap`.
import fs from 'node:fs';
import path from 'node:path';

import { analysedSince, pageVersion, whenIdle } from '../settle.mjs';

export const fixture = 'swap_reset';

export async function run({ page, shot, step, expect, section, project }) {
  const main = path.join(project, 'src/main.nsm');
  const lockFile = path.join(project, 'src/main.lock.toml');
  const source = fs.readFileSync(main, 'utf8');
  const lock = fs.readFileSync(lockFile, 'utf8');
  const r1 = async () => {
    const d = await page.evaluate(async () => (await fetch('/api/board?name=LedExample', { cache: 'no-store' })).json());
    return d.parts.find((p) => p.path === 'r1').refdes;
  };
  const refdes = await r1();

  step('open the BOM: the resistor has a Swap button, though a row stands for it');
  await section('bom');
  await page.waitForSelector('table.grid');
  const line = page.locator(`tr.dr[data-hv-ref="${refdes}"]`);
  expect((await line.getAttribute('data-sourcing')) !== 'ambiguous', 'the resistor line is resolved');
  expect((await line.locator('.swap-btn').count()) === 1, 'the resistor line has a Swap button');
  const sku = async () => (await page.locator(`tr.dr[data-hv-ref="${refdes}"] td.sku`).innerText()).trim();
  expect((await sku()) === 'C25104', 'the lock\'s row, 330 ohm');

  step('Swap: the rows near the pick, each with its check and the line of the lock it writes');
  await line.locator('.swap-btn').click();
  const panel = page.locator('[data-testid="swap-panel"]');
  await panel.locator('table.swap-rows tr').first().waitFor();
  await whenIdle(page);
  const rows = panel.locator('table.swap-rows tr');
  expect((await rows.count()) === 3, 'three rows near the pick');
  const first = await rows.first().innerText();
  expect(first.includes('0402WGF3600TCE (UNI-ROYAL)') && first.includes('resistance'), `the nearest row first, 360 ohm, with the value it changes (${first})`);
  expect(first.includes('Passes'), 'its check passes');
  expect(first.includes('mpn = "0402WGF3300TCE"') && first.includes('mpn = "0402WGF3600TCE"') && first.includes('held'), `the lock's line before and after (${first})`);
  expect((await panel.locator('tr[data-check="passes"]').count()) === 3, 'every row passes the checks');
  expect((await panel.innerText()).includes('R1 is 0402WGF3300TCE'), 'what the part is now');
  await shot('swap-reset-panel');

  step('Use this: the row is held in the lock, the source is as it was, and the line has the new part');
  const before = await pageVersion(page);
  await rows.first().getByRole('button', { name: 'Use this' }).click();
  await analysedSince(page, before);
  expect(fs.readFileSync(main, 'utf8') === source, 'the source is not changed');
  const held = fs.readFileSync(lockFile, 'utf8');
  expect(held.includes('r1 = { held = "chosen with the swap", manufacturer = "UNI-ROYAL", mpn = "0402WGF3600TCE" }'), 'the lock holds the row');
  expect(held.includes('mpn = "KT-0603R"'), 'and keeps the other parts\' rows');
  await page.waitForFunction((ref) => document.querySelector(`tr.dr[data-hv-ref="${ref}"] td.sku`)?.textContent.trim() === 'C270607', refdes);
  await whenIdle(page);
  expect((await sku()) === 'C270607', 'the line has the new part');
  expect((await panel.count()) === 0, 'the panel closed');
  await shot('swap-reset-held');

  step('put the lock back');
  const after = await pageVersion(page);
  fs.writeFileSync(lockFile, lock);
  await analysedSince(page, after);
}
