import { useId } from "react";

import type { FocusRating } from "../lib/types";

interface FocusRatingIconProps {
  rating: FocusRating;
  className?: string;
}

export function FocusRatingIcon({
  rating,
  className = "h-5 w-5",
}: FocusRatingIconProps) {
  const gradId = useId();

  return (
    <svg
      viewBox="0 0 24 24"
      aria-hidden="true"
      className={className}
      fill="none"
    >
      <defs>
        <radialGradient id={gradId} cx="35%" cy="30%" r="70%">
          <stop offset="0%" stopColor="#FDE047" />
          <stop offset="100%" stopColor="#F59E0B" />
        </radialGradient>
      </defs>

      <circle
        cx="12"
        cy="12"
        r="10.25"
        fill={`url(#${gradId})`}
        stroke="#D97706"
        strokeWidth="0.9"
      />

      {rating === "focused" && (
        <>
          {/* Ojos de estrella en acento focus */}
          <path
            d="M8.2 6.8l.75 1.55 1.7.24-1.23 1.2.29 1.7-1.51-.8-1.52.8.29-1.7-1.23-1.2 1.7-.24L8.2 6.8z"
            fill="#DF4848"
          />
          <path
            d="M15.8 6.8l.75 1.55 1.7.24-1.23 1.2.29 1.7-1.51-.8-1.52.8.29-1.7-1.23-1.2 1.7-.24L15.8 6.8z"
            fill="#DF4848"
          />
          {/* Sonrisa abierta */}
          <path
            d="M7.6 13.7c.9 2.3 2.7 3.4 4.4 3.4s3.5-1.1 4.4-3.4H7.6z"
            fill="#3B2314"
          />
          <path
            d="M9.6 15.8c.75.45 1.6.7 2.4.7s1.65-.25 2.4-.7"
            stroke="#F87171"
            strokeWidth="1.2"
            strokeLinecap="round"
          />
        </>
      )}

      {rating === "neutral" && (
        <>
          <circle cx="8.7" cy="10" r="1.25" fill="#3B2314" />
          <circle cx="15.3" cy="10" r="1.25" fill="#3B2314" />
          <path
            d="M8.5 14.3c1.05 1.25 2.2 1.8 3.5 1.8s2.45-.55 3.5-1.8"
            stroke="#3B2314"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </>
      )}

      {rating === "distracted" && (
        <>
          {/* Cejas ligeramente caídas */}
          <path
            d="M6.4 8.3c.9-.55 1.9-.75 2.9-.55M17.6 8.3c-.9-.55-1.9-.75-2.9-.55"
            stroke="#3B2314"
            strokeWidth="1.2"
            strokeLinecap="round"
          />
          {/* Párpados bajos cerrados */}
          <path
            d="M6.8 11c.55.8 1.25 1.15 2 1.15s1.45-.35 2-1.15M13.2 11c.55.8 1.25 1.15 2 1.15s1.45-.35 2-1.15"
            stroke="#3B2314"
            strokeWidth="1.4"
            strokeLinecap="round"
          />
          {/* Boca pensativa hacia abajo */}
          <path
            d="M9.1 16.1c.85-.95 1.85-1.4 2.9-1.4s2.05.45 2.9 1.4"
            stroke="#3B2314"
            strokeWidth="1.45"
            strokeLinecap="round"
          />
        </>
      )}
    </svg>
  );
}
