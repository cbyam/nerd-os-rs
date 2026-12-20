// Mirrors `system::error` in components/rust_core/src/system.rs
export const BOARD_ERROR_STRINGS: Record<number, string> = {
  0: '',
  1: 'MINER OVERHEATED',
  2: 'VREG OVERHEATED',
  3: 'PSU FAULT',
  4: 'CURRENT PROTECTION',
  5: 'VOLTAGE PROTECTION',
  6: 'VERIFY FAILED',
  7: 'TEMP SENSOR FAULT',
  8: 'FAN FAULT',
};

/** The hardware protection errors; 6 (coinbase verification) is not one. */
const HARDWARE_BOARD_ERRORS = [1, 2, 3, 4, 5, 7, 8];

export function boardErrorStr(code: number | undefined): string {
  if (!code) return '';
  return BOARD_ERROR_STRINGS[code] ?? 'ERROR';
}

/** The translation key of the hint shown with a hardware protection error. */
export function hardwareBoardErrorHint(code: number | undefined): string {
  return `HOME.BOARD_ERROR_HINT_${code}`;
}

/** A hardware protection error as text; '' for none or another error. */
export function hardwareBoardError(code: number | undefined): string {
  return code && HARDWARE_BOARD_ERRORS.includes(code) ? boardErrorStr(code) : '';
}
