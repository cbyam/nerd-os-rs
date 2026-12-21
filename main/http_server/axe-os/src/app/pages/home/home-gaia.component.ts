import { ChangeDetectionStrategy, Component, Input, inject } from '@angular/core';
import { Observable, catchError, map, of, shareReplay, switchMap, timer } from 'rxjs';

import { ISystemV2 } from '../../models/ISystemV2';
import { IDashboardV2, IDashboardV2Pool } from '../../models/IDashboardV2';
import { ITuner } from '../../models/ITuner';
import { SystemService } from '../../services/system.service';
import { isGaiaDarkTheme } from '../../@theme/gaia-themes';
import { HOME_CFG } from './home.cfg';
import { HomeComponent } from './home.component';
import { toPct } from './tiles/utils';

/**
 * Dashboard for the "Gaia" theme (NerdAxeGaia).
 *
 * Inherits all data handling (polling, chart, history, lifecycle) from
 * HomeComponent and only brings its own template, styles and the helpers its
 * layout needs. HomeShellComponent decides which of the two dashboards is shown,
 * so the default dashboard stays free of Gaia-specific code.
 */
@Component({
  selector: 'app-home-gaia',
  templateUrl: './home-gaia.component.html',
  styleUrls: ['./home.component.scss', './home-gaia.component.scss'],
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class HomeGaiaComponent extends HomeComponent {
  /** The Gaia Ops themes: the same dashboard with the operator cards. */
  @Input() ops = false;

  // Theme colors are selected through Nebular, not a separate localStorage key.
  public get isGaiaDark(): boolean {
    return isGaiaDarkTheme(this.currentThemeName)
      || (!this.currentThemeName && (document.body.classList.contains('nb-theme-gaia-dark') || document.body.classList.contains('nb-theme-gaia-dark-ops')));
  }

  protected override get hashrateColor(): string {
    return this.isGaiaDark ? '#2f81f7' : '#E8B23C';
  }

  protected override get asicChartColor(): string {
    return this.isGaiaDark ? '#55d0d8' : HOME_CFG.colors.asicTemp;
  }

  protected override get vregChartColor(): string {
    return this.isGaiaDark ? '#59caa9' : HOME_CFG.colors.vregTemp;
  }

  protected override get fillTemperatureAreas(): boolean {
    return !this.isGaiaDark;
  }

  private readonly sysService = inject(SystemService);

  // Wi-Fi details, device model and firmware version for the uptime card and footer
  public sysInfo$: Observable<ISystemV2> = this.sysService.getSystemV2();

  // ── Gaia Ops: the operator cards ───────────────────────────────────────────
  // Subscribed through the async pipe inside *ngIf="ops", so Gaia and
  // Gaia-Dark make none of these requests.

  /** What the tuner does (its moves take minutes: every 10 s is plenty). */
  public readonly tuner$: Observable<ITuner | null> = timer(0, 10000).pipe(
    switchMap(() => this.sysService.getTuner().pipe(catchError(() => of(null)))),
    shareReplay({ bufferSize: 1, refCount: true }),
  );

  /** The saved trims and core voltage (for the chips' clocks while the
   * tuner is off). */
  public readonly savedAsic$: Observable<SavedAsic | null> = timer(0, 30000).pipe(
    switchMap(() => this.sysService.getSettingsV2().pipe(
      map(st => ({ trims: st.chipTrims ?? [], coreVoltage: st.coreVoltage })),
      catchError(() => of(null)),
    )),
    shareReplay({ bufferSize: 1, refCount: true }),
  );

  /** One entry per detected chip, in chain order. */
  public chipViews(info: IDashboardV2, tuner: ITuner | null, saved: SavedAsic | null): ChipView[] {
    const p = info.performance;
    const count = Math.max(0, Math.min(p.chipsDetected ?? p.asicCount, p.asicCount));
    const tuning = !!tuner && tuner.mode !== 'manual';
    const trims = (tuning ? tuner?.chipTrims : saved?.trims) ?? [];
    const perMhz = (p.smallCoreCount ?? 0) / 1000;
    // all chips in one unit, picked from the fastest expected chip: a
    // BM1370 at 600 MHz gives 1.22 TH/s, a BM1366 at 485 MHz 0.43 TH/s
    let ref = 0;
    for (let i = 0; i < count; i++) {
      ref = Math.max(ref, (p.frequency + (trims[i] ?? 0)) * perMhz, p.chips?.[i]?.hashRate ?? 0);
    }
    const digits = ref < 1000 ? '1.0-0' : '1.2-2';
    const views: ChipView[] = [];
    for (let i = 0; i < count; i++) {
      const c = p.chips?.[i];
      const ghs = c?.hashRate ?? 0;
      const err = c?.errorHashRate ?? 0;
      const trim = trims[i] ?? 0;
      const mhz = p.frequency + trim;
      const expected = mhz * perMhz;
      const ratio = expected > 0 ? ghs / expected : 0;
      const errPct = ghs + err > 0 ? (err / (ghs + err)) * 100 : 0;
      const temp = info.thermal.asicTemps?.[i];
      // the tuner's limits: under 97 % of its clock's hashrate a chip loses
      // cores; under 92 % it is unstable
      const level: ChipView['level'] =
        ratio >= 0.97 && errPct < 1 ? 'ok' : ratio >= 0.92 && errPct < 2 ? 'warn' : 'crit';
      views.push({ index: i, ghs, expected, ratio, errPct, mhz, trim, temp: temp && temp > 0 ? temp : null, level, ref, digits });
    }
    return views;
  }

  /** Arc of a chip gauge: its hashrate over what its clock should give. */
  public chipArc(c: ChipView): string {
    return this.gaugeArc(Math.min(c.ratio, 1) * 100, 0, 100);
  }

  public trackByChip(_i: number, c: ChipView): number {
    return c.index;
  }

  /** The core voltage set (mV): the tuner's point while it runs. */
  public coreVoltageSet(tuner: ITuner | null, saved: SavedAsic | null): number | null {
    if (tuner && tuner.mode !== 'manual' && tuner.point) return tuner.point.coreVoltage;
    return saved?.coreVoltage ?? null;
  }

  /** "12 s", "4 min", "1 h 5 min". */
  public ageText(s: number | null | undefined): string {
    if (s == null) return '—';
    if (s < 60) return `${s} s`;
    if (s < 3600) return `${Math.floor(s / 60)} min`;
    return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
  }

  /** The coinbase check of a pool: 'off', 'wait' (nothing checked yet),
   * 'ok' or 'fail'. */
  public coinbaseState(poolIdx: number): 'off' | 'wait' | 'ok' | 'fail' {
    if (this.getPoolVerifyMode(poolIdx) === 0) return 'off';
    const color = this.getPoolVerificationColor(poolIdx);
    if (color === null) return 'wait';
    return color === '#f44336' ? 'fail' : 'ok';
  }

  /** The pool has any of the operator's timing. */
  public hasTiming(pool: IDashboardV2Pool | null | undefined): boolean {
    return !!pool && (pool.shareResponseMs != null || pool.lastShareAge != null
      || pool.blockChangeAge != null || pool.blockLagMs != null);
  }

  /**
   * stroke-dasharray for a circular gauge ring (r=42 => circumference ~263.9).
   * Returns "<filled> <circumference>" so the colored arc fills `pct` of the ring.
   */
  public gaugeArc(value: number, min: number, max: number): string {
    const C = 263.9;
    const SPAN = C * 0.75; // 270° arc (a quarter is left open at the bottom)
    const pct = Math.max(0, Math.min(100, toPct(value, min, max)));
    return `${((pct / 100) * SPAN).toFixed(1)} ${C}`;
  }

  /**
   * Color level for a gauge based on how FULL it is (its fill %):
   *   < 70%  -> 'ok'   (green)
   *   70-90% -> 'warn' (yellow)
   *   >= 90% -> 'crit' (red)
   */
  public gaugeLevel(value: number, min: number, max: number): 'ok' | 'warn' | 'crit' {
    const pct = Math.max(0, Math.min(100, toPct(value, min, max)));
    if (pct >= 90) return 'crit';
    if (pct >= 70) return 'warn';
    return 'ok';
  }

  // ── NEROQ+ dashboard helpers (gaia) ────────────────────────────────────────
  public clamp100(n: number): number { return Math.max(0, Math.min(100, Number(n) || 0)); }
  public pctOf(a: number, b: number): number { const d = Number(b) || 0; return d ? (Number(a) / d) * 100 : 0; }
  public effLabel(j: number): string { const v = Number(j) || 0; if (v <= 0) return '—'; if (v < 25) return 'Good'; if (v < 40) return 'Fair'; return 'High'; }

  // SVG sparklines: deterministic gentle waves (no jitter on change-detection).
  // `seed` varies the shape per metric; width/height match the SVG viewBox.
  private static readonly SPARK_W = 90;
  private static readonly SPARK_H = 28;
  /** How many values the pool card shows (diff, best, rejected or for solo mining the last block; ping and loss if supported; the share in dual pool mode). */
  public poolStatCount(pool: any): number {
    // solo mining: the node's last block instead of rejected, once known
    const third = pool?.activeProtocol !== 2 || pool?.blockHeight ? 1 : 0;
    return 2 + third + (this.supportsPing(pool?.host) ? 2 : 0) + (this.isDualPool ? 1 : 0);
  }

  public get sparkW(): number { return HomeGaiaComponent.SPARK_W; }
  public get sparkH(): number { return HomeGaiaComponent.SPARK_H; }

  private sparkSeries(seed: number): number[] {
    const N = 26;
    const out: number[] = [];
    for (let i = 0; i < N; i++) {
      const v = 0.5 + 0.30 * Math.sin(i * 0.72 + seed) + 0.12 * Math.sin(i * 1.9 + seed * 1.7);
      out.push(Math.max(0.08, Math.min(0.92, v)));
    }
    return out;
  }

  /** Polyline points for a sparkline. */
  public sparkPoints(seed: number): string {
    const w = HomeGaiaComponent.SPARK_W, h = HomeGaiaComponent.SPARK_H, pad = 2;
    const s = this.sparkSeries(seed);
    return s.map((v, i) => {
      const x = (i / (s.length - 1)) * w;
      const y = h - (v * (h - pad * 2) + pad);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    }).join(' ');
  }

  /** Closed polygon points for the soft area fill under a sparkline. */
  public sparkArea(seed: number): string {
    const w = HomeGaiaComponent.SPARK_W, h = HomeGaiaComponent.SPARK_H;
    return `0,${h} ${this.sparkPoints(seed)} ${w},${h}`;
  }

  /**
   * stroke-dasharray for a SEMICIRCULAR mini gauge (180° arc, r=43 in the SVG).
   * Fills the arc from the min end up to the value's position in [min,max].
   */
  public halfGaugeArc(value: number, min: number, max: number): string {
    const C = Math.PI * 43; // semicircle arc length (≈ 135.09)
    const pct = Math.max(0, Math.min(100, toPct(value, min, max)));
    return `${((pct / 100) * C).toFixed(1)} ${C.toFixed(1)}`;
  }

  // Chart time-range buttons (NEROQ+ header). Only ranges inside the chart zoom
  // limits are offered: the firmware keeps at most 3 h of dashboard history, and
  // longer windows would be clamped to that while the button still showed e.g. "1D".
  private static readonly RANGE_MS: Record<string, number> = {
    '1H': 3_600_000, '2H': 7_200_000, '3H': 10_800_000,
  };
  public chartRanges: string[] = Object.keys(HomeGaiaComponent.RANGE_MS).filter((r) => {
    const ms = HomeGaiaComponent.RANGE_MS[r];
    return ms >= HOME_CFG.xAxis.minWindowMs && ms <= HOME_CFG.xAxis.maxWindowMs;
  });
  public chartRange: string = '1H';
  public setChartRange(label: string): void {
    this.chartRange = label;
    const ms = HomeGaiaComponent.RANGE_MS[label];
    if (ms) { try { this.setChartWindowMs(ms); } catch { /* clamp / ignore */ } }
  }
}

/** The saved ASIC values the operator cards need. */
export interface SavedAsic {
  trims: number[];
  coreVoltage: number;
}

/** One chip of the ASICs card. */
export interface ChipView {
  index: number;
  /** valid hashrate and what its clock should give (GH/s) */
  ghs: number;
  expected: number;
  ratio: number;
  errPct: number;
  /** its clock (base + trim) and the trim (MHz) */
  mhz: number;
  trim: number;
  /** only chips that report a temperature (BM1368); null elsewhere */
  temp: number | null;
  level: 'ok' | 'warn' | 'crit';
  /** the hashrate that picks the card's unit, and the digits for it */
  ref: number;
  digits: string;
}
