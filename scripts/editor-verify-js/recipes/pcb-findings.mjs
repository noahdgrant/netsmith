// Findings on the PCB canvas: what is wrong with the board is listed with where it is, a click
// zooms to it and marks it, the list follows the edits, and Re-check runs KiCad's check.
import { whenIdle } from '../settle.mjs';
import { BOARD, PART, drag, fresh, openPcb, partAt, scene, settled } from '../pcb-helpers.mjs';

export const fixture = 'outline_and_pours';

export async function run(tools) {
  const { page, shot, step, expect } = tools;
  await fresh(tools);
  await openPcb(page);

  step('a clean board has no findings');
  await page.waitForSelector('[data-testid=findings-chip]');
  expect((await page.locator('[data-testid=findings-chip]').innerText()) === 'no findings', 'the chip says no findings');

  step('lock the regulator and drag a capacitor onto it: findings appear, with coordinates');
  // A part with no entry gives way to one dragged onto it (P4 4.2.1: every entry is an obstacle),
  // so the regulator is locked first, and the two then overlap.
  const held = await partAt(page, PART.regulator);
  await page.mouse.click(held.centre.x, held.centre.y);
  await page.keyboard.press('l');
  await settled(page, held.scene.layoutStamp);
  const cap = await partAt(page, PART.inputCap);
  const reg = await partAt(page, PART.regulator);
  const stamp = cap.scene.layoutStamp;
  await page.mouse.click(cap.centre.x, cap.centre.y);
  await drag(page, cap.centre, { x: reg.centre.x + 3, y: reg.centre.y });
  await settled(page, stamp);
  await page.waitForSelector('[data-testid=findings-chip].bad');
  await page.locator('.side-tabs button', { hasText: 'Findings' }).click();
  await page.waitForSelector('[data-testid=finding]');
  const rows = await page.locator('[data-testid=finding]').allInnerTexts();
  expect(rows.some((r) => r.includes('overlap') && /\d+\.\d\d, \d+\.\d\d/.test(r)), `an overlap finding with its coordinates (${rows[0].replace(/\n/g, ' | ')})`);
  expect((await page.locator('.pcb-overlay .mark').count()) >= 1, 'the finding is marked on the board');
  await shot('findings');

  step('the board with its findings downloads as KiCad files, as it is placed and not routed (issue 1001)');
  const kicad = page.locator('[data-testid=pcb-kicad]');
  expect((await kicad.innerText()) === 'Download KiCad board', 'the toolbar has the download button');
  const href = await kicad.getAttribute('href');
  expect(href === `/api/pcb/kicad?board=${encodeURIComponent(BOARD)}`, `the button asks for this board's files (${href})`);
  // The zip's names are stored as they are: read from the bytes the server sends.
  const zip = await page.evaluate(async (url) => {
    const r = await fetch(url);
    const bytes = new Uint8Array(await r.arrayBuffer());
    return { status: r.status, type: r.headers.get('content-type'), disposition: r.headers.get('content-disposition'), magic: String.fromCharCode(bytes[0], bytes[1]), text: new TextDecoder('latin1').decode(bytes) };
  }, href);
  expect(zip.status === 200 && zip.type === 'application/zip' && zip.magic === 'PK', `a zip answers (${zip.status} ${zip.type})`);
  expect(/attachment; filename="[^"]+\.placed-kicad\.zip"/.test(zip.disposition), `it is a download (${zip.disposition})`);
  for (const file of ['.placed.kicad_pcb', '.placed.kicad_pro', '.placed.findings.txt']) {
    expect(zip.text.includes(file), `the zip holds the ${file} file`);
  }

  step('click a finding: the canvas zooms to it, marks it and selects its parts');
  const zoomBefore = await page.locator('.pcb-host .zoombar span').innerText();
  await page.locator('[data-testid=finding]', { hasText: 'overlap' }).first().click();
  await whenIdle(page);
  expect((await page.locator('.pcb-host .zoombar span').innerText()) !== zoomBefore, 'the zoom changed');
  expect((await page.locator('.pcb-overlay .mark.on').count()) === 1, 'one finding is highlighted');
  expect((await page.locator('[data-testid=part-inspector] h3').innerText()).match(/^2 PARTS/i), 'the two parts are selected');
  await shot('finding-clicked');

  step('undo the move: the finding goes without Re-check');
  await page.getByRole('button', { name: 'Fit' }).click();
  await page.keyboard.press('Control+z');
  await page.waitForSelector('[data-testid=findings-chip].ok');
  expect((await page.locator('[data-testid=finding]').count()) === 0, 'no finding left');
  await shot('clean-again');

  step('Re-check asks KiCad and says what KiCad did, as the server reports it');
  await page.keyboard.press('Control+Shift+z');
  await page.waitForSelector('[data-testid=findings-chip].bad');
  await page.locator('.side-tabs button', { hasText: 'Findings' }).click();
  // The answer of the check, not the click: the page redraws a moment after it.
  const answered = page.waitForResponse((r) => r.url().includes('/api/pcb/drc') && r.request().method() === 'POST');
  await page.locator('[data-testid=recheck]').click();
  await answered;
  await page.waitForFunction(() => !document.querySelector('[data-testid=recheck]')?.textContent?.includes('Checking'), null);
  // What the server says now: KiCad's state for this layout, and whether it found kicad-cli at all.
  const server = await page.evaluate(async (b) => {
    const findings = await (await fetch(`/api/pcb/findings?board=${encodeURIComponent(b)}`)).json();
    const project = await (await fetch('/api/project')).json();
    return { state: findings.kicad, note: findings.kicadNote, found: project.kicad, kicad: findings.findings.filter((f) => f.source === 'kicad').length };
  }, BOARD);
  console.log(`    server: kicad state ${server.state}, kicad-cli found ${server.found}, ${server.kicad} KiCad finding(s)`);
  // Every wording the page has, by the state the server reports (`pcb/kicad.ts`): a check that ran,
  // one that failed, or one not asked. Where kicad-cli is not found the list says so once, as its own
  // state (`.kicad-missing`: title and the fix), and has no line beside the button and no red note.
  const WORDS = { ran: 'with KiCad', unavailable: 'KiCad unavailable', not_run: 'KiCad not run' };
  expect(!!WORDS[server.state], `the server's state is one the page knows (${server.state})`);
  if (server.found) {
    await page.waitForFunction((state) => document.querySelector('[data-testid=kicad-state]')?.getAttribute('data-state') === state, server.state);
    const shown = await page.locator('[data-testid=kicad-state]').innerText();
    expect(shown === WORDS[server.state], `the page's line matches the server's state ${server.state} (${shown})`);
    expect((await page.locator('.kicad-missing').count()) === 0, 'no "not found" state when kicad-cli is there');
  } else {
    await page.waitForSelector('.kicad-missing');
    expect((await page.locator('[data-testid=kicad-state]').count()) === 0, 'no line beside the button when kicad-cli is not found: the state says it');
    expect((await page.locator('.note-line.bad').count()) === 0, 'no red note repeating it');
    const said = await page.locator('[data-testid=findings]').innerText();
    const times = said.split('KiCad not found').length - 1;
    expect(times === 1, `"KiCad not found" is said once in the findings list (${times})`);
    expect(/KICAD_CLI/.test(await page.locator('.kicad-missing').innerText()), 'it says how to fix it');
  }
  if (server.state === 'ran') {
    const kicad = await page.locator('[data-testid=finding] .tag', { hasText: 'KiCad' }).count();
    expect(kicad > 0 && kicad === server.kicad, `KiCad's findings are listed (${kicad})`);
    expect((await page.locator('[data-testid=finding]', { hasText: 'courtyards_overlap' }).count()) === 1, 'KiCad names the courtyard overlap');
  } else if (server.found) {
    expect((await page.locator('.note-line.bad').innerText()).length > 0, 'the note says why KiCad did not run');
  }
  const s = await scene(page);
  expect(s.parts.length === 12, 'the board is as it was');
  await shot('rechecked');
}
