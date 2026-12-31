//@ts-check
const path = require('path');
const { PHASE_DEVELOPMENT_SERVER } = require('next/constants');
const { withSeedReload } = require('./plugins/with-seed-reload');

/** @type {import('next').NextConfig} */
const nextConfig = {
  trailingSlash: true,
  images: { unoptimized: true },
  outputFileTracingRoot: path.join(__dirname, '../..'),
  // Type errors are the guardrail here (`nx run web:typecheck`); no ESLint.
  eslint: { ignoreDuringBuilds: true },
  transpilePackages: ['@ontology/sdk', '@osdk/client'],
  webpack: (config) => {
    config.resolve.alias = {
      ...config.resolve.alias,
      '@ontology/sdk': path.resolve(
        __dirname,
        '../../ontology/osdk-output/ontology/esm',
      ),
    };
    return config;
  },
};

module.exports = (phase, { defaultConfig }) => {
  const config = {
    ...nextConfig,
    ...('agentRules' in defaultConfig && { agentRules: false }),
  };
  if (phase !== PHASE_DEVELOPMENT_SERVER) return config;
  // Development must not overwrite a concurrently generated production build.
  config.distDir = '.next-dev';
  if (process.env.NEXT_PUBLIC_USE_LOCAL_ONTOLOGY !== 'true') return config;
  return withSeedReload(config);
};
