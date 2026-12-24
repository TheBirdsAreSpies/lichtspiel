// The charts of the dashboard and statistics: stacked bars (BarChart), lines over time (LineChart) and weekdays by
// hours (HeatChart), with their tooltips.
import { mount, type VueWrapper } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../src/i18n';
import BarChart from '../src/components/BarChart.vue';
import HeatChart from '../src/components/HeatChart.vue';
import LineChart from '../src/components/LineChart.vue';

let w: VueWrapper | null = null;
const fmt = (v: number, full?: boolean) => (full ? `${v} min` : String(v));
function mountIt(c: object, props: Record<string, unknown>) {
  w = mount(c as never, { props: props as never, global: { stubs: { teleport: true } }, attachTo: document.body });
  return w;
}
const tip = (w: VueWrapper) => w.findAll('.viztip .tl').map(l => l.text());

beforeEach(() => setLang('en'));
afterEach(() => { w?.unmount(); w = null; document.body.innerHTML = ''; });

describe('stacked bars', () => {
  const KEYS: [string, string, string][] = [['movie', 'Movies', 'red'], ['episode', 'Episodes', 'blue']];
  it('one piece per part above zero; the axis up to a round number; the tooltip with the sum, also for the first bar', async () => {
    const w = mountIt(BarChart, { keys: KEYS, fmt, buckets: [
      { label: 'Mon', tip: 'Monday', parts: { movie: 90, episode: 40 } }, { label: 'Tue', tip: 'Tuesday', parts: { episode: 30 } }, { label: 'Wed', tip: 'Wednesday', parts: {} },
    ] });
    expect(w.findAll('g').map(g => g.findAll('path').length)).toEqual([2, 1, 0]);
    expect(w.findAll('text.tick').map(t => t.text()).slice(0, 5)).toEqual(['0', '50', '100', '150', '200']);
    expect(w.findAll('.legend span').map(s => s.text())).toEqual(['Movies', 'Episodes']);
    await w.findAll('rect')[0].trigger('mousemove', { clientX: 10, clientY: 10 });
    expect(tip(w)).toEqual(['Monday', 'Movies90 min', 'Episodes40 min', 'Together130 min']);
    await w.findAll('rect')[0].trigger('mouseleave');
    expect(w.find('.viztip').exists()).toBe(false);
  });

  it('nothing yet: an axis to 1, no bars', () => {
    const w = mountIt(BarChart, { keys: KEYS.slice(0, 1), fmt, buckets: [{ label: 'Mon', tip: 'Monday', parts: {} }] });
    expect(w.findAll('path')).toHaveLength(0);
    expect(w.findAll('text.tick').at(4)?.text()).toBe('1');
  });
});

describe('lines over time', () => {
  const T0 = 1_700_000_000;
  it('a gap breaks the line and its shading; the pointer shows the nearest time with each value', async () => {
    const w = mountIt(LineChart, { fmt, times: [T0, T0 + 60, T0 + 120, T0 + 180], series: [
      { name: 'CPU', color: 'red', values: [10, null, 30, 40], fill: true }, { name: 'Disk', color: 'blue', values: [1, 2, 3, 4] },
    ] });
    const [area, cpu, disk] = w.findAll('path').map(p => p.attributes('d') || '');
    expect(cpu.match(/M/g)).toHaveLength(2);
    expect(area.match(/Z/g)).toHaveLength(2);
    expect(disk.match(/M/g)).toHaveLength(1);
    expect(w.findAll('.legend span').map(s => s.text())).toEqual(['CPU', 'Disk']);
    vi.spyOn(w.get('svg').element, 'getBoundingClientRect').mockReturnValue({ left: 0, top: 0, width: 600, height: 150 } as DOMRect);
    // About a third along: the second time, where the CPU has no value.
    await w.get('rect').trigger('mousemove', { clientX: 230, clientY: 50 });
    expect(tip(w).slice(1)).toEqual(['CPU–', 'Disk2 min']);
    expect(w.findAll('circle')).toHaveLength(1);
    await w.get('rect').trigger('mouseleave');
    expect(w.find('.viztip').exists()).toBe(false);
  });

  it('no values yet: said; a fixed top (as for percentages)', () => {
    let w = mountIt(LineChart, { fmt, times: [], series: [{ name: 'CPU', color: 'red', values: [] }] });
    expect(w.text()).toContain('Collecting values…');
    w.unmount();
    w = mountIt(LineChart, { fmt, max: 100, times: [T0], series: [{ name: 'CPU', color: 'red', values: [3] }] });
    expect(w.findAll('text.tick').slice(0, 5).map(t => t.text())).toEqual(['0', '25', '50', '75', '100']);
  });
});

describe('weekdays by hours', () => {
  it('Monday first; the stronger the more; an empty hour plain; the tooltip with its hour', async () => {
    const grid = Array.from({ length: 7 }, () => Array(24).fill(0));
    grid[0][20] = 120; grid[6][23] = 30;
    const w = mountIt(HeatChart, { grid, fmt });
    expect(w.findAll('g').map(g => g.get('text').text())).toEqual(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']);
    const cell = (d: number, h: number) => w.findAll('g')[d].findAll('rect')[h];
    expect(cell(0, 20).attributes('fill-opacity')).toBe('1');
    expect(Number(cell(6, 23).attributes('fill-opacity'))).toBeCloseTo(0.385);
    expect(cell(1, 0).attributes('fill')).toBe('var(--panel2)');
    await cell(6, 23).trigger('mousemove', { clientX: 5, clientY: 5 });
    expect(tip(w)).toEqual(['Sun 23–00', '30 min']);
  });
});
