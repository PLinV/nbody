FROM node:22-alpine
WORKDIR /app

# dépendance 
COPY package.json package-lock.json ./
RUN npm ci --omit=dev

# le code
COPY . /app

# dossier de données donne accés au user 
RUN mkdir -p /data && chown node:node /data

ENV PORT=4000 \
    DATA_DIR=/data

EXPOSE 4000

USER node

CMD [ "node", "server.js" ]