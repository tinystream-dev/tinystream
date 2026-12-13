// SPDX-License-Identifier: AGPL-3.0-or-later

import { ASPECT, WORDMARK } from '@cobia/shared/logo'
import Svg, { Defs, LinearGradient, Path, Stop } from 'react-native-svg'
import { useTheme } from '../theme/ThemeProvider'

/** The wordmark `size` points tall in the scheme's colours: Layered gets web's soft gradient, the others flat ink. */
export function Logo({ size }: { size: number }) {
  const { style, tokens } = useTheme()
  return (
    <Svg width={size * ASPECT} height={size} viewBox="0 0 1600 500" accessibilityLabel="Cobia">
      {style === 'layered' && (
        <Defs>
          <LinearGradient id="wordmark" x1="0" y1="0" x2="0" y2="1">
            <Stop offset="0" stopColor={tokens.ink} />
            <Stop offset="1" stopColor={tokens.ink} stopOpacity={0.86} />
          </LinearGradient>
        </Defs>
      )}
      <Path d={WORDMARK} fill={style === 'layered' ? 'url(#wordmark)' : tokens.ink} />
    </Svg>
  )
}
