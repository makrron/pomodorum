import { useRef, useState } from "react";

import { useI18n } from "../lib/i18n";
import type { DialMode } from "../store/usePomodorumStore";

interface SessionDialProps {
  mode: DialMode;
  isIdle: boolean;
  isOverflow: boolean;
  isActive: boolean;
  minutesValue: number;
  formattedTime: string;
  progressFraction: number;
  accentColor: string;
  onSurfaceColor?: boolean;
  timeRangeLabel: string;
  snapIntervalMins: number;
  onDialChange: (mode: DialMode, mins: number) => void;
  onAdjustMinutes?: (delta: number) => void;
}

function polarToCartesian(cx: number, cy: number, r: number, angleDeg: number) {
  const rad = ((angleDeg - 90) * Math.PI) / 180;
  return {
    x: cx + r * Math.cos(rad),
    y: cy + r * Math.sin(rad),
  };
}

function describeSector(
  cx: number,
  cy: number,
  r: number,
  startAngle: number,
  endAngle: number,
): string {
  const sweep = endAngle - startAngle;
  if (Math.abs(sweep) >= 359.5) {
    return `M ${cx} ${cy - r} A ${r} ${r} 0 1 1 ${cx - 0.01} ${cy - r} Z`;
  }
  const start = polarToCartesian(cx, cy, r, startAngle);
  const end = polarToCartesian(cx, cy, r, endAngle);
  const largeArc = Math.abs(sweep) > 180 ? 1 : 0;
  const sweepFlag = sweep >= 0 ? 1 : 0;
  return `M ${cx} ${cy} L ${start.x} ${start.y} A ${r} ${r} 0 ${largeArc} ${sweepFlag} ${end.x} ${end.y} Z`;
}

function getPointerAngleDeg(
  svg: SVGSVGElement,
  clientX: number,
  clientY: number,
): number {
  const rect = svg.getBoundingClientRect();
  const dx = clientX - (rect.left + rect.width / 2);
  const dy = clientY - (rect.top + rect.height / 2);
  let deg = (Math.atan2(dy, dx) * 180) / Math.PI + 90;
  if (deg < 0) deg += 360;
  return deg;
}

function shortestAngleDelta(prev: number, next: number): number {
  let delta = next - prev;
  if (delta > 180) delta -= 360;
  if (delta <= -180) delta += 360;
  return delta;
}

export function SessionDial({
  mode,
  isIdle,
  isOverflow,
  isActive,
  minutesValue,
  formattedTime,
  progressFraction,
  accentColor,
  onSurfaceColor = false,
  timeRangeLabel,
  snapIntervalMins,
  onDialChange,
  onAdjustMinutes,
}: SessionDialProps) {
  const svgRef = useRef<SVGSVGElement | null>(null);
  const lastAngleRef = useRef<number | null>(null);
  const signedMinsRef = useRef<number>(25);
  const [dragging, setDragging] = useState(false);
  const { t } = useI18n();

  const size = 236;
  const cx = size / 2;
  const cy = size / 2;
  const tickOuter = 104;
  const sectorRadius = 72;

  const angleDeg = isIdle
    ? mode === "focus"
      ? (Math.min(60, Math.max(1, minutesValue)) / 60) * 360
      : -(Math.min(60, Math.max(1, minutesValue)) / 60) * 360
    : Math.min(1, Math.max(0, progressFraction)) * 360;

  const extraLapAngle =
    isIdle && mode === "focus" && minutesValue > 60
      ? (Math.min(60, minutesValue - 60) / 60) * 360
      : 0;

  const handTip = polarToCartesian(
    cx,
    cy,
    88,
    extraLapAngle > 0 ? extraLapAngle : angleDeg,
  );

  const commitSignedMinutes = (rawSigned: number) => {
    const clamped = Math.max(-60, Math.min(120, rawSigned));
    const snap = Math.max(1, snapIntervalMins);
    if (clamped >= 0) {
      const snapped = Math.max(
        snap,
        Math.min(120, Math.round(clamped / snap) * snap),
      );
      onDialChange("focus", snapped);
    } else {
      const snapped = Math.max(
        snap,
        Math.min(60, Math.round(Math.abs(clamped) / snap) * snap),
      );
      onDialChange("break", snapped);
    }
  };

  const handlePointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!isIdle || !svgRef.current) return;
    setDragging(true);
    e.currentTarget.setPointerCapture?.(e.pointerId);

    const deg = getPointerAngleDeg(svgRef.current, e.clientX, e.clientY);
    if (!Number.isFinite(deg)) return;
    const currentSigned = mode === "focus" ? minutesValue : -minutesValue;
    const currentHandDeg = (((currentSigned % 60) + 60) % 60) * 6;
    lastAngleRef.current = deg;

    if (Math.abs(shortestAngleDelta(currentHandDeg, deg)) <= 36) {
      signedMinsRef.current = currentSigned;
      return;
    }

    if (mode === "break" && deg >= 180) {
      signedMinsRef.current = -((360 - deg) / 6);
    } else {
      signedMinsRef.current = deg === 0 ? 60 : deg / 6;
    }
    commitSignedMinutes(signedMinsRef.current);
  };

  const handlePointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!dragging || !isIdle || !svgRef.current) return;
    const deg = getPointerAngleDeg(svgRef.current, e.clientX, e.clientY);
    if (!Number.isFinite(deg)) return;
    if (lastAngleRef.current !== null) {
      const deltaDeg = shortestAngleDelta(lastAngleRef.current, deg);
      lastAngleRef.current = deg;
      signedMinsRef.current = Math.max(
        -60,
        Math.min(120, signedMinsRef.current + deltaDeg / 6),
      );
      commitSignedMinutes(signedMinsRef.current);
    } else {
      lastAngleRef.current = deg;
    }
  };

  const handlePointerEnd = (e: React.PointerEvent<SVGSVGElement>) => {
    if (dragging) {
      setDragging(false);
      lastAngleRef.current = null;
      e.currentTarget.releasePointerCapture?.(e.pointerId);
    }
  };

  const stepMinutes = (delta: number) => {
    if (delta > 0) {
      if (mode === "break") {
        const next = minutesValue - delta;
        if (next <= 0) onDialChange("focus", delta);
        else onDialChange("break", next);
      } else {
        onDialChange("focus", Math.min(120, minutesValue + delta));
      }
    } else {
      const absDelta = Math.abs(delta);
      if (mode === "focus") {
        const next = minutesValue - absDelta;
        if (next <= 0) onDialChange("break", absDelta);
        else onDialChange("focus", next);
      } else {
        onDialChange("break", Math.min(60, minutesValue + absDelta));
      }
    }
  };

  const handleWheel = (e: React.WheelEvent<SVGSVGElement>) => {
    if (!isIdle) return;
    e.preventDefault();
    const step = snapIntervalMins || 5;
    stepMinutes(e.deltaY < 0 ? step : -step);
  };

  const handleKeyDown = (e: React.KeyboardEvent<SVGSVGElement>) => {
    if (!isIdle) return;
    const step = e.shiftKey ? 1 : Math.max(1, snapIntervalMins);
    if (e.key === "ArrowUp" || e.key === "ArrowRight") {
      e.preventDefault();
      stepMinutes(step);
    } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
      e.preventDefault();
      stepMinutes(-step);
    } else if (e.key === "Home") {
      e.preventDefault();
      onDialChange(mode, Math.max(1, snapIntervalMins));
    } else if (e.key === "End") {
      e.preventDefault();
      onDialChange(mode, 60);
    }
  };

  const sectorColor = isOverflow
    ? "rgba(255, 255, 255, 0.28)"
    : mode === "break"
      ? onSurfaceColor
        ? "rgba(255, 255, 255, 0.28)"
        : "var(--dial-break-sector)"
      : accentColor;

  const handColor = isOverflow
    ? "#FFFFFF"
    : mode === "break"
      ? onSurfaceColor
        ? "#E5E2E2"
        : "var(--dial-break-hand)"
      : accentColor;

  const tickColor = onSurfaceColor
    ? "rgba(255,255,255,0.65)"
    : "var(--dial-tick)";
  const majorTickColor = onSurfaceColor ? "#FFFFFF" : "var(--dial-tick-major)";
  const dialFaceColor = onSurfaceColor ? "rgba(0,0,0,0.16)" : "var(--dial-face)";
  const dialRingColor = onSurfaceColor
    ? "rgba(255,255,255,0.22)"
    : "var(--dial-ring)";
  const hubFillColor = onSurfaceColor ? "#FFFFFF" : "var(--dial-hub)";
  const hubStrokeColor = onSurfaceColor
    ? "rgba(0,0,0,0.25)"
    : "var(--dial-hub-stroke)";

  const adjustBtnClass = onSurfaceColor
    ? "tabular-nums flex h-8 w-8 items-center justify-center rounded-full bg-black/25 text-xs font-medium text-white/90 transition hover:bg-black/40"
    : "tabular-nums flex h-8 w-8 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)]";

  return (
    <div className="flex flex-col items-center select-none">
      <svg
        ref={svgRef}
        width={size}
        height={size}
        viewBox={`0 0 ${size} ${size}`}
        role="slider"
        aria-label={t("focus.dialAria")}
        aria-valuemin={1}
        aria-valuemax={120}
        aria-valuenow={minutesValue}
        tabIndex={isIdle ? 0 : -1}
        onKeyDown={handleKeyDown}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerEnd}
        onPointerCancel={handlePointerEnd}
        onWheel={handleWheel}
        className={isIdle ? "cursor-grab active:cursor-grabbing" : ""}
      >
        {/* Fondo del disco interior */}
        <circle
          cx={cx}
          cy={cy}
          r={sectorRadius}
          fill={dialFaceColor}
          stroke={dialRingColor}
          strokeWidth={1.5}
        />

        {/* Sector relleno */}
        {Math.abs(angleDeg) > 0.5 && (
          <path
            d={describeSector(cx, cy, sectorRadius, 0, angleDeg)}
            fill={sectorColor}
            fillOpacity={isOverflow ? 0.55 : 0.42}
          />
        )}

        {/* Segunda vuelta (>60m) */}
        {extraLapAngle > 0.5 && (
          <path
            d={describeSector(cx, cy, sectorRadius + 8, 0, extraLapAngle)}
            fill={sectorColor}
            fillOpacity={0.28}
          />
        )}

        {/* 60 marcas de reloj */}
        {Array.from({ length: 60 }).map((_, i) => {
          const a = i * 6;
          const isMajor = i % 5 === 0;
          const inner = isMajor ? tickOuter - 12 : tickOuter - 6;
          const p1 = polarToCartesian(cx, cy, inner, a);
          const p2 = polarToCartesian(cx, cy, tickOuter, a);
          return (
            <line
              key={i}
              x1={p1.x}
              y1={p1.y}
              x2={p2.x}
              y2={p2.y}
              stroke={isMajor ? majorTickColor : tickColor}
              strokeWidth={isMajor ? 2 : 1.1}
              strokeLinecap="round"
            />
          );
        })}

        {/* Aguja */}
        <line
          x1={cx}
          y1={cy}
          x2={handTip.x}
          y2={handTip.y}
          stroke={handColor}
          strokeWidth={3.2}
          strokeLinecap="round"
        />

        {/* Eje central */}
        <circle
          cx={cx}
          cy={cy}
          r={10}
          fill={hubFillColor}
          stroke={hubStrokeColor}
          strokeWidth={2}
        />
      </svg>

      {/* Contador digital tabular */}
      <div
        className={`tabular-nums mt-1 text-[34px] leading-tight font-medium tracking-tight ${
          onSurfaceColor ? "text-white" : "text-[var(--text-primary)]"
        }`}
        data-testid="timer-display"
      >
        {isOverflow ? `+${formattedTime}` : formattedTime}
      </div>

      {/* Píldora de rango horario flanqueada por -5 / +5 en activo */}
      <div className="mt-2 flex items-center gap-3">
        {isActive && !isOverflow && onAdjustMinutes && (
          <button
            type="button"
            onClick={() => onAdjustMinutes(-5)}
            aria-label={t("focus.minus5")}
            className={adjustBtnClass}
          >
            -5
          </button>
        )}

        <div
          className={`tabular-nums rounded-full border px-3.5 py-1 text-xs font-medium ${
            onSurfaceColor
              ? "border-white/35 bg-black/15 text-white"
              : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]"
          }`}
        >
          {timeRangeLabel}
        </div>

        {isActive && !isOverflow && onAdjustMinutes && (
          <button
            type="button"
            onClick={() => onAdjustMinutes(5)}
            aria-label={t("focus.plus5")}
            className={adjustBtnClass}
          >
            +5
          </button>
        )}
      </div>

      {isIdle && (
        <div className="mt-2.5 flex flex-wrap items-center justify-center gap-1.5">
          <div className="mr-1 flex items-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5 text-[11px]">
            <button
              type="button"
              onClick={() => onDialChange("focus", mode === "focus" ? minutesValue : 25)}
              className={`rounded-full px-2 py-0.5 font-medium transition ${
                mode === "focus"
                  ? "bg-[var(--accent-focus)] text-white"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("nav.focus")}
            </button>
            <button
              type="button"
              onClick={() => onDialChange("break", mode === "break" ? minutesValue : 5)}
              className={`rounded-full px-2 py-0.5 font-medium transition ${
                mode === "break"
                  ? "bg-[#565656] text-white"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("focus.breakLabel")}
            </button>
          </div>

          {(mode === "break" ? [5, 10, 15] : [15, 25, 50, 90]).map((mins) => (
            <button
              key={mins}
              type="button"
              onClick={() => onDialChange(mode, mins)}
              className={`tabular-nums rounded-full px-2.5 py-0.5 text-[11px] font-medium transition ${
                minutesValue === mins
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)] hover:text-[var(--text-primary)]"
              }`}
            >
              {mins}m
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
