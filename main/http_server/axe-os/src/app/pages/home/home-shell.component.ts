import { ChangeDetectionStrategy, Component } from '@angular/core';
import { NbThemeService } from '@nebular/theme';
import { distinctUntilChanged, map, startWith } from 'rxjs';
import { isGaiaTheme, isOpsTheme } from '../../@theme/gaia-themes';

type HomeShellMode = 'normal' | 'gaia' | 'gaia-ops';

/**
 * Route target for /home: renders the dashboard that belongs to the active theme.
 * The "Gaia" theme gets its own dashboard (HomeGaiaComponent), every other theme
 * the default one (HomeComponent); the Gaia Ops themes get the Gaia dashboard with
 * the operator cards. Switching the theme swaps the component.
 */
@Component({
  selector: 'app-home-shell',
  templateUrl: './home-shell.component.html',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class HomeShellComponent {
  readonly mode$ = this.themeService.onThemeChange().pipe(
    map((theme): string => theme?.name),
    startWith(this.themeService.currentTheme),
    map((name): HomeShellMode => (isOpsTheme(name) ? 'gaia-ops' : isGaiaTheme(name) ? 'gaia' : 'normal')),
    distinctUntilChanged(),
  );

  constructor(private themeService: NbThemeService) {}
}
