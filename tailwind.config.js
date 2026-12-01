/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        console: {
          white: "#fbfbfb",
          stripe: "#eef0f2",
          rim: "#d5d9de",
          steel: "#9aa3ad",
          ink: "#3c4148",
          soft: "#6b737c",
        },
        sky: {
          glow: "#e3f6fd",
          light: "#8fdaf6",
          DEFAULT: "#34beed",
          deep: "#0b8cc4",
          ink: "#086b96",
        },
        felt: {
          light: "#2f9a62",
          DEFAULT: "#1f7a4d",
          dark: "#145236",
        },
        suit: {
          red: "#d23a3a",
          black: "#2b2f35",
        },
        chip: {
          gold: "#f2b632",
        },
      },
      fontFamily: {
        rounded: ['"M PLUS Rounded 1c"', "system-ui", "sans-serif"],
        mono: ['"JetBrains Mono"', "ui-monospace", "monospace"],
      },
      boxShadow: {
        tile: "0 1px 0 #fff inset, 0 2px 0 rgba(255,255,255,.6) inset, 0 6px 18px rgba(60,65,72,.12), 0 1px 2px rgba(60,65,72,.18)",
        button: "0 1px 0 #fff inset, 0 3px 0 #c6ccd2, 0 6px 12px rgba(60,65,72,.15)",
        pressed: "0 1px 0 #fff inset, 0 1px 0 #c6ccd2",
      },
    },
  },
  plugins: [],
};
