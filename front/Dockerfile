FROM node:22-alpine AS build
WORKDIR /app

COPY package-lock.json package.json ./
RUN npm ci 

COPY . /app

RUN npm run build  

FROM nginxinc/nginx-unprivileged:1.27-alpine         
COPY --from=build /app/dist /usr/share/nginx/html
COPY ./nginx/default.conf.template /etc/nginx/templates/
EXPOSE 8080