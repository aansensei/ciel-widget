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

// Seamless 360px tiled ridges for far and near parallax cloud banks.
const FAR_RIDGE = [0, 360]
  .map(
    (x) =>
      `M${x} 196V154L${x + 30} 142 ${x + 62} 152 ${x + 98} 130 ${x + 136} 148 ` +
      `${x + 178} 140 ${x + 216} 158 ${x + 258} 126 ${x + 298} 144 ${x + 332} 128 ${x + 360} 154V196Z`
  )
  .join("");

const MID_CLOUD = [0, 360]
  .map(
    (x) =>
      `M${x} 196V168L${x + 26} 158 ${x + 66} 166 ${x + 112} 148 ${x + 152} 164 ` +
      `${x + 196} 156 ${x + 240} 170 ${x + 286} 146 ${x + 324} 160 ${x + 360} 168V196Z`
  )
  .join("");

const NEAR_CLOUD = [0, 360]
  .map(
    (x) =>
      `M${x} 196V184L${x + 42} 172 ${x + 82} 183 ${x + 130} 169 ${x + 184} 185 ` +
      `${x + 236} 175 ${x + 288} 186 ${x + 330} 172 ${x + 360} 184V196Z`
  )
  .join("");

/**
 * 5-layer cel-shaded lapis sky scene inspired by Live2D parallax:
 * Layer 0: atmospheric sky bands & crisp diagonal light shafts
 * Layer 1: far drifting cloud ridge & celestial halo ring
 * Layer 2: floating crystal island citadel (focal point on right) + orbiting shards
 * Layer 3: mid/near drifting cel cloud banks
 * Layer 4: twinkling stars, rising aqua motes, shooting star
 *
 * Uses preserveAspectRatio="xMaxYMax slice" so proportions stay crisp across
 * 360x620, 330x500 and 300x400 with the focal spire anchored to the right.
 */
export function HeroScene({ paused = false }: { paused?: boolean }) {
  return (
    <svg
      className={`hero-scene ${paused ? "is-paused" : ""}`}
      viewBox="0 0 360 196"
      preserveAspectRatio="xMaxYMax slice"
      aria-hidden="true"
    >
      <defs>
        <clipPath id="ciel-spire-clip">
          <path d="M286 30 314 70 305 138 282 146 258 134 252 72Z" />
        </clipPath>
      </defs>

      {/* Layer 0: atmospheric light shafts (right side) & subtle cel arc */}
      <g className="layer-sky">
        <path
          d="M204 0H242L318 196H268Z"
          style={{ fill: "var(--sky-ray)" }}
          opacity="0.11"
        />
        <path
          d="M276 0H300L360 156V196H334Z"
          style={{ fill: "var(--sky-ray)" }}
          opacity="0.09"
        />
        <path
          d="M170 196C198 118 258 64 360 56V196Z"
          style={{ fill: "var(--sky-horizon)" }}
          opacity="0.16"
        />
      </g>

      {/* Layer 1: far drifting ridge & orbital ring behind citadel */}
      <g className="layer-far">
        <g className="cloud cloud-far" opacity="0.34">
          <path d={FAR_RIDGE} style={{ fill: "var(--cloud1)" }} />
        </g>
        <g transform="translate(284 118)">
          <g className="halo-spin">
            <ellipse
              cx="0"
              cy="0"
              rx="50"
              ry="15"
              transform="rotate(-14)"
              fill="none"
              style={{ stroke: "var(--ring-sky)" }}
              strokeWidth="1.25"
              strokeDasharray="18 7 4 7"
              opacity="0.72"
            />
            <ellipse
              cx="0"
              cy="0"
              rx="40"
              ry="10"
              transform="rotate(24)"
              fill="none"
              style={{ stroke: "var(--ring-sky)" }}
              strokeWidth="0.95"
              opacity="0.4"
            />
          </g>
        </g>
      </g>

      {/* Layer 2: focal floating crystal citadel on right (sits cleanly below toolbar on all 3 sizes) */}
      <g className="layer-citadel">
        <g transform="translate(0 14) scale(0.92)" style={{ transformOrigin: "284px 140px" }}>
        <g className="float-island">
          {/* Island underside facets */}
          <path d="M234 134 284 128 336 136 312 162 282 174 252 158Z" style={{ fill: "var(--island-dark)" }} />
          <path d="M234 134 284 128 282 174 252 158Z" style={{ fill: "var(--island-mid)" }} />
          <path d="M284 128 336 136 312 162 282 174Z" style={{ fill: "var(--island-shade)" }} />
          {/* Sunlit island rim */}
          <path d="M234 134 260 124 286 121 314 125 336 136 306 142 262 141Z" style={{ fill: "var(--island-top)" }} />
          <path d="M242 133 262 126 286 124 310 127 328 135 304 138 264 137Z" style={{ fill: "var(--island-rim)" }} opacity="0.65" />

          {/* Left flanking spire */}
          <g>
            <path d="M254 88 266 102 262 134 246 132 244 104Z" style={{ fill: "var(--gem-mid)" }} />
            <path d="M254 88 266 102 256 109Z" style={{ fill: "var(--gem-hi)" }} />
            <path d="M254 88 256 109 244 104Z" style={{ fill: "var(--gem-light)" }} />
            <path d="M256 109 266 102 262 134 254 132Z" style={{ fill: "var(--gem-deep)" }} />
          </g>

          {/* Right flanking spire */}
          <g>
            <path d="M318 92 330 106 326 135 308 134 307 108Z" style={{ fill: "var(--gem-mid)" }} />
            <path d="M318 92 330 106 318 112Z" style={{ fill: "var(--gem-hi)" }} />
            <path d="M318 92 318 112 307 108Z" style={{ fill: "var(--gem-light)" }} />
            <path d="M318 112 330 106 326 135 316 135Z" style={{ fill: "var(--gem-deep)" }} />
          </g>

          {/* Centerpiece obelisk crystal */}
          <g>
            <path d="M286 30 314 70 305 138 282 146 258 134 252 72Z" style={{ fill: "var(--gem-mid)" }} />
            <path d="M286 30 314 70 286 78Z" style={{ fill: "var(--gem-hi)" }} />
            <path d="M286 30 286 78 252 72Z" style={{ fill: "var(--gem-light)" }} />
            <path d="M252 72 286 78 282 122 258 134Z" style={{ fill: "var(--gem-lit-side)" }} />
            <path d="M286 78 314 70 305 138 282 122Z" style={{ fill: "var(--gem-deep)" }} />
            <path d="M258 134 282 122 282 146Z" style={{ fill: "var(--gem-dark)" }} />
            <path d="M282 122 305 138 282 146Z" style={{ fill: "var(--gem-abyss)" }} />
            {/* Crisp cel specular ridge lines */}
            <path
              d="M286 30 286 78 282 122 282 146"
              fill="none"
              style={{ stroke: "var(--gem-edge)" }}
              strokeWidth="1.25"
              opacity="0.82"
            />
            <path
              d="M252 72 286 78 314 70"
              fill="none"
              style={{ stroke: "var(--gem-edge)" }}
              strokeWidth="1.1"
              opacity="0.6"
            />
            {/* Clipped sweeping glint */}
            <g clipPath="url(#ciel-spire-clip)">
              <path
                className="glint"
                d="M220 26H240L212 152H192Z"
                style={{ fill: "var(--gem-edge)" }}
              />
            </g>
          </g>

          {/* Small front crystal crown */}
          <path d="M282 114 294 128 282 144 270 128Z" style={{ fill: "var(--gem-hi)" }} opacity="0.85" />
          <path d="M282 114 294 128 282 144Z" style={{ fill: "var(--gem-light)" }} opacity="0.8" />
        </g>
        </g>
      </g>

      {/* Layer 2b: orbiting crystal shards (stronger parallax) */}
      <g className="layer-shards">
        <g className="float float-b">
          <use
            href="#ciel-gem"
            x="326"
            y="72"
            width="20"
            height="30"
            transform="rotate(20 336 87)"
          />
        </g>
        <g className="float float-c">
          <use
            href="#ciel-gem"
            x="220"
            y="88"
            width="16"
            height="24"
            transform="rotate(-24 228 100)"
          />
        </g>
        <g className="float float-d">
          <use
            href="#ciel-gem"
            x="240"
            y="148"
            width="11"
            height="17"
            transform="rotate(14 245 156)"
          />
        </g>
      </g>

      {/* Layer 3: mid and near drifting cel clouds */}
      <g className="layer-near">
        <g className="cloud cloud-mid" opacity="0.5">
          <path d={MID_CLOUD} style={{ fill: "var(--cloud1)" }} />
        </g>
        <g className="cloud cloud-near">
          <path d={NEAR_CLOUD} style={{ fill: "var(--cloud2)" }} />
        </g>
      </g>

      {/* Layer 4: crisp twinkling stars, rising aqua motes, shooting star */}
      <g className="layer-motes">
        <g className="shoot-wrap">
          <path
            className="shoot-line"
            d="M0 0L28 12"
            style={{ stroke: "var(--star-color)" }}
          />
        </g>
        <g style={{ fill: "var(--star-color)" }}>
          <use className="star" href="#ciel-star" x="196" y="70" width="9" height="9" />
          <use className="star star-b" href="#ciel-star" x="336" y="54" width="12" height="12" />
          <use className="star star-c" href="#ciel-star" x="214" y="126" width="7" height="7" />
          <use className="star star-d" href="#ciel-star" x="242" y="64" width="6" height="6" />
          <use className="star star-b" href="#ciel-star" x="316" y="66" width="6" height="6" />
        </g>
        <g style={{ fill: "var(--mote-color)" }}>
          <rect className="mote mote-a" x="244" y="144" width="3" height="3" transform="rotate(45 245.5 145.5)" />
          <rect className="mote mote-b" x="322" y="136" width="2.6" height="2.6" transform="rotate(45 323.3 137.3)" />
          <rect className="mote mote-c" x="274" y="118" width="2.4" height="2.4" transform="rotate(45 275.2 119.2)" />
          <rect className="mote mote-d" x="304" y="150" width="3" height="3" transform="rotate(45 305.5 151.5)" />
        </g>
      </g>
    </svg>
  );
}
