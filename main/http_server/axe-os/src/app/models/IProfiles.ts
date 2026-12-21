import { ISettingsV2Fan } from './ISettingsV2';
import { TuneMode } from './ITuner';

/** The settings a profile may hold (a subset of PATCH /api/v2/settings: ASIC, tuner and fans). */
export interface IProfileSettings {
    frequency?: number;
    coreVoltage?: number;
    /** absent with a frequency or voltage: applying sets the tuner to manual */
    tuneMode?: TuneMode;
    fans?: Partial<ISettingsV2Fan>[];
}

export interface IProfile {
    id?: number;
    name: string;
    settings: IProfileSettings;
}

export interface IProfiles {
    max: number;
    active: number | null;
    profiles: IProfile[];
}
