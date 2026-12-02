FROM node:24-slim

ENV NODE_ENV=production
WORKDIR /app
COPY package.json package-lock.json* ./
RUN npm install --omit=dev --no-audit --no-fund
COPY server.js .

EXPOSE 8080
CMD ["node", "server.js"]
