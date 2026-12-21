/** The tuner's modes (`tuneMode` of the settings and profiles). */
export type TuneMode = 'manual' | 'default' | 'eco' | 'max';

export const TUNE_MODES: TuneMode[] = ['manual', 'default', 'eco', 'max'];

export interface ITunerPoint {
    frequency: number;
    coreVoltage: number;
}

export interface ITunerChip {
    hashRate: number;
    errorPct: number;
    hashRatio: number;
}

export interface ITunerWindow {
    hashRate: number;
    errorPct: number;
    worstChipErrorPct: number;
    hashRatio: number;
    jPerTh: number;
    power: number;
    maxPower: number;
    maxAsicTemp: number;
    maxVrTemp: number;
    fanAvg: number;
    chips: ITunerChip[];
}

/** GET /api/v2/tuner: only `mode` while the tuner is off (manual). */
export interface ITuner {
    mode: TuneMode;
    phase?: 'fixed' | 'climbing' | 'trimming voltage' | 'tuning chips' | 'watching';
    point?: ITunerPoint;
    chipTrims?: number[];
    locked?: ITunerPoint | null;
    last?: string | null;
    progress?: number;
    window?: ITunerWindow | null;
}
