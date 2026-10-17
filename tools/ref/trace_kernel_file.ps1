$d = Join-Path $env:TEMP 'ssref'
New-Item -ItemType Directory -Force $d | Out-Null
$etl = Join-Path $d 'kfile.etl'
Remove-Item "$d\*" -Force -ErrorAction SilentlyContinue
logman create trace ssref -p "Microsoft-Windows-Kernel-File" 0x90 0xff -o $etl -ets | Out-File "$d\log.txt"
Start-Sleep -Seconds 200
logman stop ssref -ets | Out-File "$d\log.txt" -Append
tracerpt $etl -o "$d\kfile.csv" -of CSV -y -summary "$d\sum.txt" | Out-File "$d\log.txt" -Append
'done' | Out-File "$d\done.txt"
