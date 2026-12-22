export function CrystalDefs() {
  return (
    <svg
      width="0"
      height="0"
      style={{ position: "absolute" }}
      aria-hidden="true"
    >
      <defs>
        <symbol id="ciel-logo" viewBox="0 0 24 24">
          <path
            d="M12 1.5 20.5 8 17.5 19 12 22.5 6.5 19 3.5 8Z"
            fill="#2b55d4"
          />
          <path d="M12 1.5 20.5 8 12.6 10Z" fill="#8cefe3" />
          <path d="M12 1.5 12.6 10 3.5 8Z" fill="#5aa9f5" />
          <path d="M12.6 10 17.5 19 12 22.5Z" fill="#1d3a9c" />
        </symbol>
        <symbol id="ciel-star" viewBox="-10 -10 20 20">
          <path d="M0-10C1-3 3-1 10 0 3 1 1 3 0 10-1 3-3 1-10 0-3-1-1-3 0-10Z" />
        </symbol>
        <symbol id="ciel-gem" viewBox="0 0 120 180">
          <path
            d="M62 2 106 44 92 128 58 178 24 120 14 50Z"
            fill="#2b55d4"
          />
          <path d="M62 2 106 44 66 60Z" fill="#9df3ea" />
          <path d="M62 2 66 60 14 50Z" fill="#62b4f7" />
          <path d="M14 50 66 60 58 122 24 120Z" fill="#3a6fe0" />
          <path d="M66 60 106 44 92 128 58 122Z" fill="#24479f" />
          <path d="M24 120 58 122 58 178Z" fill="#1d3a9c" />
          <path d="M58 122 92 128 58 178Z" fill="#152c7a" />
          <path
            d="M62 2 66 60 58 122 58 178"
            fill="none"
            stroke="#d9fbff"
            strokeWidth="1.2"
            opacity=".75"
          />
          <path
            d="M14 50 66 60 106 44"
            fill="none"
            stroke="#d9fbff"
            strokeWidth="1.2"
            opacity=".6"
          />
        </symbol>
      </defs>
    </svg>
  );
}

export function CielLogo({ size = 20 }: { size?: number }) {
  return (
    <svg width={size} height={size} aria-hidden="true">
      <use href="#ciel-logo" />
    </svg>
  );
}

const FAR_CLOUD = [0, 360]
  .map((x) => `M${x} 196V160L${x + 34} 146 ${x + 58} 156 ${x + 96} 134 ${x + 132} 154 ${x + 170} 148 ${x + 214} 168 ${x + 258} 138 ${x + 292} 152 ${x + 322} 130 ${x + 360} 160V196Z`)
  .join("");

const NEAR_CLOUD = [0, 360]
  .map((x) => `M${x} 196V182L${x + 42} 170 ${x + 78} 182 ${x + 128} 168 ${x + 182} 186 ${x + 236} 174 ${x + 286} 186 ${x + 330} 170 ${x + 360} 182V196Z`)
  .join("");

/** Sky header art: drifting cel clouds, floating crystals, twinkling stars, a passing shooting star. */
export function HeroScene() {
  return (
    <svg
      className="hero-scene"
      viewBox="0 0 360 196"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <clipPath id="ciel-gem-clip">
          <path d="M62 2 106 44 92 128 58 178 24 120 14 50Z" />
        </clipPath>
      </defs>
      <path className="shoot" d="M196 14 232 30" />
      <g className="cloud cloud-far" opacity=".45">
        <path d={FAR_CLOUD} style={{ fill: "var(--cloud1)" }} />
      </g>
      <g fill="#dff9ff">
        <use className="star" href="#ciel-star" x="196" y="48" width="10" height="10" />
        <use className="star star-b" href="#ciel-star" x="330" y="50" width="15" height="15" />
        <use className="star star-c" href="#ciel-star" x="204" y="124" width="7" height="7" />
        <use className="star star-d" href="#ciel-star" x="304" y="22" width="6" height="6" />
      </g>
      <g className="float">
        <g transform="translate(232 44) scale(0.7333)">
          <use href="#ciel-gem" width="120" height="180" />
          <g clipPath="url(#ciel-gem-clip)">
            <path className="glint" d="M-70 0H-40L-90 180H-120Z" />
          </g>
        </g>
      </g>
      <g className="float float-b">
        <use href="#ciel-gem" x="312" y="112" width="24" height="36" transform="rotate(18 324 130)" />
      </g>
      <g className="float float-c">
        <use href="#ciel-gem" x="214" y="90" width="17" height="26" transform="rotate(-22 222 103)" />
      </g>
      <g className="cloud cloud-near">
        <path d={NEAR_CLOUD} style={{ fill: "var(--cloud2)" }} />
      </g>
    </svg>
  );
}
