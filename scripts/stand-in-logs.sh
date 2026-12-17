#!/bin/sh
# Prints the state of the two stand-in stores, `dynamodb` and `s3`, and the
# parts of their logs that hold no value a run generates. CI's logs are
# public, and the stand-ins' logs can name an access key or quote a request
# or a table item, so a job never prints them whole. ci.yml's `hosted` job
# and release.yml's `browser` job run this script after a failure:
#
#   sh scripts/stand-in-logs.sh
#
# It prints only the parts that it names: the time, the severity and the
# source line that wrote each line of SeaweedFS's log, a few fixed error
# texts, DynamoDB Local's settings, and the classes and stack frames of its
# exceptions, never a message. The source lines are those of the versions
# that the workflows pin by digest. A container that docker cannot inspect
# is skipped. The test hosted_stores::printed runs this script against a
# fake docker.
at='^[0-9T:.-]+Z +'
source="${at}[IWEF][0-9]{4} [0-9:.]+ +[A-Za-z0-9_]+\.go:[0-9]+"
errors='panic:|fatal error:|no space left on device|too many open files|connection refused|connection reset by peer|broken pipe|i/o timeout|context deadline exceeded|context canceled'
settings="${at}(Port|InMemory|Version|SharedDb|shouldDelayTransientStatuses):[[:space:]]+(true|false|[0-9.]+)"
class='([a-z][a-z0-9]*\.)+[A-Z][A-Za-z0-9]*(Exception|Error)'
frame='at [A-Za-z0-9_$./]+\([A-Za-z0-9_]+\.java:[0-9]+\)'
for name in dynamodb s3; do
  docker inspect --format "$name is {{.State.Status}}, exit code {{.State.ExitCode}}, out of memory {{.State.OOMKilled}}" "$name" || continue
  docker logs --timestamps "$name" 2>&1 | grep -oE "$source|$errors|$settings|$class|$frame" || echo "its log holds no line that this step prints"
done
