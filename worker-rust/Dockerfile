FROM rust:1 AS build 
WORKDIR /app

COPY . . 

RUN cargo build --release --locked  

FROM gcr.io/distroless/cc-debian13
COPY --from=build /app/target/release/worker ./

EXPOSE 9100

USER nonroot

CMD [ "/worker" ]