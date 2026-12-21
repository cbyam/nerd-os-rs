/** The Gaia family of themes: Gaia, Gaia-Dark and their Ops variants. */
export const GAIA_THEMES = ['gaia', 'gaia-dark', 'gaia-ops', 'gaia-dark-ops'];

/** A theme with Gaia's look (and dashboard). */
export function isGaiaTheme(name: string | null | undefined): boolean {
  return !!name && GAIA_THEMES.includes(name);
}

/** Gaia's dark variant, with or without the operator cards. */
export function isGaiaDarkTheme(name: string | null | undefined): boolean {
  return name === 'gaia-dark' || name === 'gaia-dark-ops';
}

/** An Ops theme: Gaia's dashboard with the operator cards. */
export function isOpsTheme(name: string | null | undefined): boolean {
  return name === 'gaia-ops' || name === 'gaia-dark-ops';
}
