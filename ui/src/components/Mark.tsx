// The Drakos mark. Paths copied verbatim from the brand kit (mark.py).
const MARK_D =
  "M62 33.2 C59.5 30.6 52 25.6 39 23.4 C29 21 15 14 4.5 6.5 C12 15.5 20.5 21.5 26.5 25 C19 23.4 11.5 22.8 5.5 23.2 C12 26 18 28.8 22 32 C20.5 41 19.5 51.5 16.5 60 L31 60 C31.5 52.5 34 48 38.5 45.6 C45 42.6 52 41.4 57 40.4 C59.4 40 61 39.2 61.2 38.4 C55 37.6 49.5 36.8 45.4 35.6 C51 35.4 57.5 34.8 62 33.2 Z M35.5 27.6 C39 25.4 43 25.2 46.6 26.4 C43.6 29.4 39.4 30.2 35.5 27.6 Z";
const SMALL_D =
  "M63 31.2 C59.5 28.8 52 25.4 39 23.4 C29 20.5 14 12.5 3 5 C11 15.5 20.5 22.4 27.5 25.6 C19.5 24 11 23.6 3.5 24.6 C11.5 27.8 18 30.6 22 33.6 C20.5 42 19 52 15.5 61 L33 61 C33 53 35 48.6 39.5 46.6 C46 43.4 53 42.6 58.5 42 C61 41.6 62.6 41 63 40.2 C56 38.8 50 37.6 45.5 36 C52 35 58 33.6 63 31.2 Z";

export function Mark({ small = false }: { small?: boolean }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" aria-hidden="true" focusable="false">
      <path d={small ? SMALL_D : MARK_D} fill="currentColor" fillRule="evenodd" />
    </svg>
  );
}
