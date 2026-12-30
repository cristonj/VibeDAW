/** The numeric keyboard follows the device locale, even when the UI is English. */
export function wholeNumber(text: string) {
  const digits = text.trim().replace(/[٠-٩۰-۹０-９]/g, (digit) => {
    const n = digit.charCodeAt(0);
    return String(n - (n >= 0xff10 ? 0xff10 : n >= 0x6f0 ? 0x6f0 : 0x660));
  });
  const value = Number(digits);
  return /^[0-9]+$/.test(digits) && Number.isSafeInteger(value) ? value : NaN;
}
