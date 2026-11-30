// Scala comune a fader e meter (dB).
export const DB_MIN = -60;
export const DB_MAX = 12;
export const pos = (db: number) => Math.max(0, Math.min(1, (db - DB_MIN) / (DB_MAX - DB_MIN)));
