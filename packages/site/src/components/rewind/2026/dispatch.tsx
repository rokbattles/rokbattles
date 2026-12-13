export function Dispatch() {
  return (
    <svg aria-hidden="true" viewBox="0 0 240 128" fill="none">
      <defs>
        <linearGradient id="parchment" x1="0" y1="0" x2=".25" y2="1">
          <stop stopColor="#fffcce" />
          <stop offset=".6" stopColor="#ffdfa0" />
          <stop offset="1" stopColor="#d58737" />
        </linearGradient>
        <linearGradient id="gold" x1="0" y1="0" x2=".18" y2="1">
          <stop stopColor="#ffffee" />
          <stop offset=".36" stopColor="#ffe7a1" />
          <stop offset=".67" stopColor="#cc7623" />
          <stop offset="1" stopColor="#fff493" />
        </linearGradient>
        <radialGradient id="wax" cx=".35" cy=".24" r=".8">
          <stop stopColor="#ff5933" />
          <stop offset=".75" stopColor="#b82115" />
          <stop offset="1" stopColor="#660e17" />
        </radialGradient>
      </defs>
      {[false, true].map((mirror) => (
        <g
          key={String(mirror)}
          transform={mirror ? "translate(240) scale(-1 1)" : undefined}
          fill="url(#gold)"
          stroke="#9e4b15"
          strokeWidth="1.2"
        >
          <path d="M66 78Q24 88 21 63L60 60Q12 70 10 42L64 50Q7 46 4 16Q25 30 55 30C80 31 84 65 66 78Z" />
          <path d="M62 70Q42 69 38 56Q22 54 18 38Q31 44 51 44Q66 44 68 58Z" />
        </g>
      ))}
      <rect
        x="55"
        y="23"
        width="130"
        height="86"
        rx="6"
        fill="url(#parchment)"
        stroke="#774214"
        strokeWidth="3"
      />
      <path d="m56 105 64-52 64 52" stroke="#b26728" strokeWidth="2" fill="url(#parchment)" />
      <path d="m55 28 65 55 65-55" fill="#8d461e" fillOpacity=".45" />
      <path
        d="m56 27 60 47q4 3 8 0l60-47"
        fill="url(#parchment)"
        stroke="#cd7529"
        strokeWidth="2"
      />
      <rect x="56" y="24" width="128" height="84" rx="5" stroke="url(#gold)" strokeWidth="4" />
      <rect x="61" y="29" width="118" height="74" rx="2" stroke="#b97729" strokeWidth="1" />
      <circle cx="120" cy="72" r="20" fill="#823821" opacity=".56" />
      <circle cx="120" cy="69" r="20" fill="url(#wax)" stroke="url(#gold)" strokeWidth="2" />
      <circle cx="120" cy="69" r="15" stroke="#ff955a" />
      <path d="M109 63l6 4 5-7 5 7 6-4-3 11h-16zm4 13h14v2h-14z" fill="url(#gold)" />
    </svg>
  );
}
