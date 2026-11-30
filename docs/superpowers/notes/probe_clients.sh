# usage: probe.sh CLIENT VIDEOID
VID=$2
if [ "$1" = visionos ]; then
UA='Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15'; CN=VISIONOS; CV=1.02; CID=101
CTX='"deviceMake":"Apple","deviceModel":"RealityDevice17,1","osName":"visionOS","osVersion":"26.5.23O471"'
else
UA='com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)'; CN=IOS_PRODUCER; CV=0.147.945; CID=92
CTX='"deviceMake":"Apple","deviceModel":"iPhone16,2","osName":"iPhone","osVersion":"18.3.2.22D82"'
fi
curl -s -w '%{time_total}' 'https://www.youtube.com/youtubei/v1/player?prettyPrint=false' -H 'Content-Type: application/json' -H "User-Agent: $UA" -H "X-YouTube-Client-Name: $CID" -H "X-YouTube-Client-Version: $CV" -d '{"context":{"client":{"clientName":"'$CN'","clientVersion":"'$CV'",'"$CTX"',"userAgent":"'"$UA"'","hl":"en"}},"videoId":"'$VID'","contentCheckOk":true,"racyCheckOk":true}' -o "p_$1_$VID.json" > t.txt
python -I -X utf8 -c "
import json,sys;d=json.load(open('p_$1_$VID.json',encoding='utf8'))
ps=d.get('playabilityStatus',{});af=d.get('streamingData',{}).get('adaptiveFormats',[])
au=[f for f in af if f['mimeType'].startswith('audio')]
print('$1','$VID',ps.get('status'),ps.get('reason'),'| audio:',[(f['itag'],'url' in f) for f in au],'| live:',d.get('videoDetails',{}).get('isLive'),'| title:',d.get('videoDetails',{}).get('title'),'| t=',open('t.txt').read())
u=[f['url'] for f in au if 'url' in f]
open('u.txt','w').write(u[-1] if u else '')
"
U=$(cat u.txt); [ -n "$U" ] && curl -s -o /dev/null -w "   GET 1MB: %{http_code} %{time_total}s\n" -H 'Range: bytes=0-1048575' "$U"
