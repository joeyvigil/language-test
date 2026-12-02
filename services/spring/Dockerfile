FROM maven:3.9-eclipse-temurin-25 AS build
WORKDIR /app
COPY pom.xml .
RUN mvn -q -B dependency:go-offline
COPY src ./src
RUN mvn -q -B package -DskipTests

FROM eclipse-temurin:25-jre
COPY --from=build /app/target/app.jar /app.jar
EXPOSE 8080
# Fixed heap (no resize pauses), throughput GC, and the JVM told explicitly it has 2 CPUs.
ENV JAVA_OPTS="-Xms512m -Xmx512m -XX:+UseParallelGC -XX:ActiveProcessorCount=2 -XX:+AlwaysPreTouch"
CMD ["sh", "-c", "exec java $JAVA_OPTS -jar /app.jar"]
