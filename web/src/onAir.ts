// Own channels: in the break after a movie the server gives the title that comes then, with its start still ahead. The
// player gets that moment by this device's clock (?air=) and counts down to it.
export const airQuery = (slot: { start: number }, serverNow: number): Record<string, string> =>
  slot.start > serverNow ? { air: String(Date.now() + slot.start - serverNow) } : {};
