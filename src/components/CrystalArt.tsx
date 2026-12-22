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

export function HeroScene() {
  return (
    <svg
      className="hero-scene"
      viewBox="0 0 360 196"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <path
        d="M0 168 34 150 58 160 96 138 132 158 170 152 214 172 258 142 292 154 322 132 360 146V196H0Z"
        style={{ fill: "var(--cloud1)" }}
        opacity=".45"
      />
      <path
        d="M0 196V184L42 172 78 184 128 170 182 188 236 176 286 188 330 172 360 180V196Z"
        style={{ fill: "var(--cloud2)" }}
      />
      <g fill="#dff9ff">
        <use href="#ciel-star" x="196" y="48" width="10" height="10" />
        <use href="#ciel-star" x="330" y="50" width="15" height="15" />
        <use
          href="#ciel-star"
          x="204"
          y="124"
          width="7"
          height="7"
          opacity=".7"
        />
      </g>
      <use href="#ciel-gem" x="232" y="44" width="88" height="132" />
      <use
        href="#ciel-gem"
        x="312"
        y="112"
        width="24"
        height="36"
        transform="rotate(18 324 130)"
      />
      <use
        href="#ciel-gem"
        x="214"
        y="90"
        width="17"
        height="26"
        transform="rotate(-22 222 103)"
      />
    </svg>
  );
}
