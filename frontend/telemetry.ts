export type DiskStatus = {
  Number: number;
  HealthStatus: string;
  BusType: string;
  FriendlyName: string;
  OperationalStatus: string;
  Temperature?: number;
  Wear?: number;
  Hours?: number;
};
export type Smart = {
  number: number;
  bus: number;
  temperature?: number;
  source?: string;
  warning?: number;
  failure?: boolean;
  wear?: number;
  hours?: number;
  cycles?: string;
  unsafe?: string;
  errors?: string;
  written?: number;
  spare?: number;
  threshold?: number;
};
function valid(n: unknown, min: number, max: number): number | undefined {
  return typeof n === "number" && Number.isFinite(n) && n >= min && n <= max
    ? n
    : undefined;
}
export function readings(native?: Smart | null, os?: DiskStatus | null) {
  // Refuse to combine snapshots for different physical devices.
  const status = native && os && native.number !== os.Number ? null : os;
  const wear = valid(native?.wear ?? status?.Wear, 0, 255);
  const life = wear === undefined ? undefined : Math.max(0, 100 - wear);
  const hours = valid(
    native?.hours ?? status?.Hours,
    0,
    Number.MAX_SAFE_INTEGER,
  );
  const temp =
    valid(native?.temperature, -40, 150) ?? valid(status?.Temperature, 1, 150);
  const flags = native?.warning || 0;
  const alerts = [
    "Low spare capacity",
    "Temperature threshold",
    "Reliability degraded",
    "Read-only mode",
    "Backup device failure",
    "Persistent memory warning",
  ].filter((_, i) => flags & (1 << i));
  if (flags & 192) alerts.push("Controller warning");
  if (native?.failure) alerts.push("Failure predicted");
  if (life === 0) alerts.push("Estimated wear limit reached");
  if (status && ["Unhealthy", "Warning"].includes(status.HealthStatus))
    alerts.push("Windows reports " + status.HealthStatus.toLowerCase());
  const warning = alerts.length > 0;
  const projection =
    wear && life && hours && !warning
      ? Number(((hours * life) / wear).toPrecision(2))
      : undefined;
  const label = warning
    ? "Warning"
    : life !== undefined
      ? life + "% life"
      : status?.HealthStatus ||
        (native?.failure === false ? "No alert" : "Unavailable");
  return {
    status,
    wear,
    life,
    hours,
    temp,
    projection,
    alerts,
    warning,
    label,
  };
}
