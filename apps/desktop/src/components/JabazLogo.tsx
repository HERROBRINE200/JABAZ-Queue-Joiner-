import React from "react";

export const JabazLogo: React.FC<{ size?: number }> = ({ size = 34 }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 512 512"
    fill="none"
    aria-label="JABAZ Emblem"
  >
    <defs>
      <linearGradient id="j-bg" x1="40" y1="24" x2="472" y2="488" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#1B0E38" />
        <stop offset="100%" stopColor="#06040C" />
      </linearGradient>
      <linearGradient id="j-purp" x1="112" y1="96" x2="384" y2="416" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#D8B4FE" />
        <stop offset="50%" stopColor="#A855F7" />
        <stop offset="100%" stopColor="#6D28D9" />
      </linearGradient>
      <linearGradient id="j-cyan" x1="150" y1="140" x2="410" y2="390" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#67E8F9" />
        <stop offset="100%" stopColor="#06B6D4" />
      </linearGradient>
    </defs>
    <rect x="24" y="24" width="464" height="464" rx="108" fill="url(#j-bg)" />
    <rect x="28" y="28" width="456" height="456" rx="104" stroke="url(#j-purp)" strokeOpacity="0.45" strokeWidth="6" />
    <path
      d="M256 76L408 164V348L256 436L104 348V164L256 76Z"
      stroke="url(#j-purp)"
      strokeWidth="16"
      strokeLinejoin="round"
    />
    <path
      d="M256 106L382 179V333L256 406L130 333V179L256 106Z"
      stroke="url(#j-cyan)"
      strokeWidth="5"
      strokeLinejoin="round"
      strokeOpacity="0.6"
    />
    <path
      d="M292 162V294C292 332 262 356 224 356C194 356 172 342 160 320L198 296C204 308 212 314 224 314C240 314 248 304 248 288V162H292Z"
      fill="url(#j-purp)"
    />
    <path d="M214 162H334L312 200H214V162Z" fill="url(#j-cyan)" />
    <path d="M320 236L360 258L320 280V236Z" fill="url(#j-cyan)" />
    <circle cx="338" cy="316" r="14" fill="#22D3EE" />
  </svg>
);
