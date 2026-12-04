import type { SVGProps } from "react";

type IconProps = SVGProps<SVGSVGElement> & { size?: number };

/**
 * Icons are drawn on a 24-unit viewBox but rendered at 12-16px, so
 * authored stroke widths are scaled up to keep the same optical weight.
 */
const STROKE_WIDTH_MULTIPLIER = 1.4;
const BASE_STROKE_WIDTH = 1.5;

function Icon({ size = 16, strokeWidth, children, ...rest }: IconProps) {
  const width =
    (strokeWidth === undefined ? BASE_STROKE_WIDTH : Number(strokeWidth)) *
    STROKE_WIDTH_MULTIPLIER;
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={width}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      {...rest}
    >
      {children}
    </svg>
  );
}

export function Search01Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.5-3.5" />
    </Icon>
  );
}

export function ChevronRightIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="m10 6 6 6-6 6" />
    </Icon>
  );
}

export function ArrowDown01Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="m17 10-5 5-5-5" />
    </Icon>
  );
}

export function ArrowLeft01Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M20 12H4" />
      <path d="m10 18-6-6 6-6" />
    </Icon>
  );
}

export function ArrowRight01Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M4 12h16" />
      <path d="m14 6 6 6-6 6" />
    </Icon>
  );
}

export function BookOpen02Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M12 6c-1.5-1.5-3.8-2-6-2H4v14h3c1.9 0 3.8.5 5 2 1.2-1.5 3.1-2 5-2h3V4h-2c-2.2 0-4.5.5-6 2Z" />
      <path d="M12 6v14" />
    </Icon>
  );
}

export function Layers01Icon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="m12 3 9 5-9 5-9-5 9-5Z" />
      <path d="m3 13 9 5 9-5" />
      <path d="m3 17 9 5 9-5" />
    </Icon>
  );
}

export function NotebookIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z" />
      <path d="M9 4v16" />
      <path d="M14 9h3" />
      <path d="M14 13h3" />
    </Icon>
  );
}

export function PackageIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="m12 3 8 4.5v9L12 21l-8-4.5v-9L12 3Z" />
      <path d="M4 7.5 12 12l8-4.5" />
      <path d="M12 12v9" />
    </Icon>
  );
}

export function PanelLeftIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M9.5 4v16" />
    </Icon>
  );
}

export function RocketIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M12 15c-2-3-2-7 0-10 2 3 2 7 0 10Z" />
      <path d="M8 9c-2.5 1.5-4 4-4 7 3 0 5-1 6-3" />
      <path d="M16 9c2.5 1.5 4 4 4 7-3 0-5-1-6-3" />
      <path d="M12 15v4" />
      <circle cx="12" cy="9" r="1" />
    </Icon>
  );
}

export function SourceCodeIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="m9 8-5 4 5 4" />
      <path d="m15 8 5 4-5 4" />
    </Icon>
  );
}

export function ExternalLinkIcon(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M13 5h6v6" />
      <path d="M19 5 10 14" />
      <path d="M18 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h5" />
    </Icon>
  );
}
