FROM oven/bun:1.4.5-slim

ENV NODE_ENV=production
WORKDIR /app
COPY package.json bun.lock ./
RUN bun install --frozen-lockfile --production
COPY server.ts .

EXPOSE 8080
CMD ["bun", "server.ts"]
