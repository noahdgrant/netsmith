import { describe, expect, it } from 'vitest';
import { tokenize } from './nsm';

const kinds = (line: string) => tokenize(line).map((t) => [line.slice(t.from, t.to), t.kind]);

describe('tokenize', () => {
  it('reads a member declaration', () => {
    expect(kinds('.r1: Resistor {')).toEqual([
      ['.', 'punct'],
      ['r1', 'member'],
      [':', 'punct'],
      ['Resistor', 'type'],
      ['{', 'punct'],
    ]);
  });

  it('reads narrowing, units, tolerances and ranges', () => {
    expect(kinds('.v &= 3.3V +/- 5%')).toEqual([
      ['.', 'punct'],
      ['v', 'member'],
      ['&=', 'operator'],
      ['3.3V', 'number'],
      ['+/-', 'operator'],
      ['5%', 'number'],
    ]);
    expect(kinds('0mA..50mA').map((t) => t[0])).toEqual(['0mA', '..', '50mA']);
    expect(kinds('1..5')[0]).toEqual(['1', 'number']);
  });

  it('reads connections and member paths', () => {
    expect(kinds('.a.pos ~> .r1 ~> .a.neg').filter((t) => t[1] === 'operator')).toEqual([
      ['~>', 'operator'],
      ['~>', 'operator'],
    ]);
    expect(kinds('stage.vout').map((t) => t[1])).toEqual(['name', 'punct', 'member']);
  });

  it('reads comments and doc comments to the end of the line', () => {
    expect(kinds('// plain')).toEqual([['// plain', 'comment']]);
    expect(kinds('/// about the next')).toEqual([['/// about the next', 'doc']]);
    expect(kinds('//! about the file')).toEqual([['//! about the file', 'doc']]);
    expect(kinds('//// four is plain')[0][1]).toBe('comment');
    expect(kinds('.a: R // tail').at(-1)).toEqual(['// tail', 'comment']);
  });

  it('reads imports, keywords and strings', () => {
    const k = kinds('import std::parts::passive::{Resistor, Led}');
    expect(k[0]).toEqual(['import', 'keyword']);
    expect(k.filter((t) => t[1] === 'namespace').map((t) => t[0])).toEqual(['std', 'parts', 'passive']);
    expect(kinds('board Led {')[0]).toEqual(['board', 'keyword']);
    expect(kinds('.pos.net &= "VIN"').at(-1)).toEqual(['"VIN"', 'string']);
  });

  it('reads a default and an enum with its variants', () => {
    expect(kinds('.current ?= 10mA..20mA')).toEqual([
      ['.', 'punct'],
      ['current', 'member'],
      ['?=', 'operator'],
      ['10mA', 'number'],
      ['..', 'operator'],
      ['20mA', 'number'],
    ]);
    expect(kinds('.a != .b')[2]).toEqual(['!=', 'operator']);
    expect(kinds('enum Drive {')[0]).toEqual(['enum', 'keyword']);
    expect(kinds('.assembly &= AssemblyMode::Hand').slice(-3)).toEqual([
      ['AssemblyMode', 'type'],
      ['::', 'punct'],
      ['Hand', 'type'],
    ]);
  });

  it('reads a generic and the generics a part provides', () => {
    expect(kinds('generic CoaxReceptacle {').slice(0, 2)).toEqual([
      ['generic', 'keyword'],
      ['CoaxReceptacle', 'type'],
    ]);
    expect(kinds('part AcmeMicroCoax provides CoaxReceptacle, RfConnector {').map((k) => k[1])).toEqual([
      'keyword',
      'type',
      'keyword',
      'type',
      'punct',
      'type',
      'punct',
    ]);
    // Both are ordinary names as a member.
    expect(kinds('.generic: Number')[1]).toEqual(['generic', 'member']);
    expect(kinds('.provides &= 1')[1]).toEqual(['provides', 'member']);
  });

  it('reads an enclosure (ADR 0132)', () => {
    expect(kinds('enclosure SnapCase {').slice(0, 2)).toEqual([
      ['enclosure', 'keyword'],
      ['SnapCase', 'type'],
    ]);
  });

  it('reads the words that begin a statement only at the start of a line, before what they take', () => {
    expect(kinds('check .x <= 5V else error "too high"').filter((k) => k[1] === 'keyword').map((k) => k[0])).toEqual(['check', 'else', 'error']);
    expect(kinds('accept .u.no_environment "a bench board"')[0]).toEqual(['accept', 'keyword']);
    expect(kinds('pins "SOT-23" {')[0]).toEqual(['pins', 'keyword']);
    expect(kinds('order (.mpn, .package) {')[0]).toEqual(['order', 'keyword']);
    expect(kinds('offer .uart0: Uart on App').map((k) => k[0] + ':' + k[1])).toEqual(['offer:keyword', '.:punct', 'uart0:member', '::punct', 'Uart:type', 'on:keyword', 'App:type']);
    expect(kinds('dc resistor(from: .a, to: .b)').slice(0, 3)).toEqual([
      ['dc', 'keyword'],
      ['resistor', 'name'],
      ['(', 'punct'],
    ]);
    expect(kinds('case backup {')[0]).toEqual(['case', 'keyword']);
    expect(kinds('support {')[0]).toEqual(['support', 'keyword']);
    expect(kinds('fn tau(r: Resistance, c: Capacitance): Time = r * c')[0]).toEqual(['fn', 'keyword']);
    // Names where a name is meant: a member, a bound name in a path, a word later in a line.
    expect(kinds('.check: Rail')[1]).toEqual(['check', 'member']);
    expect(kinds('.order &= 1')[1]).toEqual(['order', 'member']);
    expect(kinds('case.pos ~ x.neg')[0]).toEqual(['case', 'name']);
  });

  it('reads the words of an expression, a curve, a group and a pin row', () => {
    expect(kinds('if given(.x) and not .y { }').filter((k) => k[1] === 'keyword').map((k) => k[0])).toEqual(['if', 'and', 'not']);
    expect(kinds('.v else 0A')[2]).toEqual(['else', 'keyword']);
    expect(kinds('.bias_ratio: Ratio over Voltage')[4]).toEqual(['over', 'keyword']);
    expect(kinds('.current: Current own optional').slice(-2)).toEqual([
      ['own', 'keyword'],
      ['optional', 'keyword'],
    ]);
    expect(kinds('.ratio ?= linear { 0V: 1, 5V: 0.8 }')[3]).toEqual(['linear', 'keyword']);
    expect(kinds('.linear &= 1')[1]).toEqual(['linear', 'member']);
    expect(kinds('.bulk: 1..8 x Capacitor').map((k) => k[0] + ':' + k[1]).slice(3)).toEqual(['1:number', '..:operator', '8:number', 'x:keyword', 'Capacitor:type']);
    expect(kinds('.lines: .width x Pin').at(-2)).toEqual(['x', 'keyword']);
    expect(kinds('.x &= 1')[1]).toEqual(['x', 'member']);
    expect(kinds('.en input "EN" "3" may_float abs_max 6V').filter((k) => k[1] === 'keyword').map((k) => k[0])).toEqual(['may_float', 'abs_max']);
    expect(kinds('.a ~ .b { .x ~ .y } except { .gnd }').filter((k) => k[1] === 'keyword').map((k) => k[0])).toEqual(['except']);
    expect(kinds('.c[0].esr').map((k) => k[1])).toEqual(['punct', 'member', 'punct', 'number', 'punct', 'punct', 'member']);
    expect(kinds('.reg: Buck<Lt8641>').map((k) => k[0]).includes('<')).toBe(true);
    expect(kinds('match .e { Mode::Run => 1 }').map((k) => k[0] + ':' + k[1])).toContain('=>:operator');
  });

  it('reads the severity of a check only after its else', () => {
    expect(kinds('check .a else warning "low"').at(-2)).toEqual(['warning', 'keyword']);
    expect(kinds('.error &= 1')[1]).toEqual(['error', 'member']);
    expect(kinds('note.x ~ .y')[0]).toEqual(['note', 'name']);
  });

  it('marks an unclosed string and a block comment as errors, as the compiler does', () => {
    expect(kinds('"open').at(-1)?.[1]).toBe('error');
    expect(kinds('/* no */')[0]).toEqual(['/*', 'error']);
  });

  it('reads a hex number and a quoted name', () => {
    expect(kinds('0x1A')).toEqual([['0x1A', 'number']]);
    expect(kinds(".'5': Pin")[1]).toEqual(["'5'", 'quoted']);
  });
});
