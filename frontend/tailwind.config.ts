import type { Config } from 'tailwindcss';

const config: Config = {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        canvas: '#ECEEF1',
        rail: '#E6E8EB',
        surface: '#F7F8FA',
        line: '#D6DAE6',
        ink: '#1F2329',
        sub: '#6F7478',
        accent: '#5E6AD2',
      },
      boxShadow: {
        card: '0 1px 2px rgba(23,35,64,0.04), 0 6px 18px rgba(23,35,64,0.05)',
      },
    },
  },
  plugins: [],
};

export default config;
