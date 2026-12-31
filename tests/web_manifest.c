#include "../app/src/cloud_index.h"
#include "../app/src/web_manifest.h"
#include <assert.h>

int main(void)
{
 const char *extensions[]={".pdf",".epub",".fb2",".fb2.zip",".mobi",".txt",".html",".djvu",".cbz"};
 for(unsigned k=0;k<sizeof extensions/sizeof extensions[0];k++){
  struct entry parts[3]={0},decoded[3]={0};
  const char *ext[]={".content",".metadata",extensions[k]};
  for(int j=0;j<3;j++){
   snprintf(parts[j].name,sizeof parts[j].name,"example%s",ext[j]);
   memset(parts[j].hash,'a'+j,64);
   parts[j].size=100+j;
  }
  char out[1024];
  int fmt=0;
  web_sort_parts(parts);
  int n=encode_index(out,sizeof out,false,parts,3,3);
  assert(n>0&&parse_index(out,n,false,decoded,3,&fmt)==3);
  for(int j=0;j<3;j++){
   assert(!strcmp(parts[j].name,decoded[j].name));
   assert(decoded[j].size==100u+decoded[j].hash[0]-'a');
  }
 }
 puts("Nine web manifest round trips OK");
}
