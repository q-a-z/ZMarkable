#pragma once
#include <string.h>
#include <stdint.h>
static int title_hex(unsigned char c){
 return c>='0'&&c<='9'?c-'0':c>='a'&&c<='f'?c-'a'+10:c>='A'&&c<='F'?c-'A'+10:-1;
}
// Decode only a valid URI-encoded Unicode name. Leave literal percentages
// and local names alone. Never split the final UTF-8 character.
static void title_copy(char *out,size_t cap,const char *in,int encoded){
 size_t n=0,good=0;
 unsigned left=0,cp=0,min=0;int unicode=0;
 while(*in){
  unsigned c=(unsigned char)*in++;
  if(encoded&&c=='%'){
   if(!in[0]||!in[1]||title_hex(in[0])<0||title_hex(in[1])<0)goto fallback;
   c=title_hex(in[0])*16+title_hex(in[1]);in+=2;
   if(c<32||c==127||c=='/'||c=='\\'||c=='"')goto fallback;
   if(c>=128)unicode=1;
  }
  if(left){
   if((c&192)!=128)goto fallback;
   cp=cp*64+(c&63);
   if(!--left&&(cp<min||cp>0x10ffff||(cp>=0xd800&&cp<=0xdfff)))goto fallback;
  }else if(c>=128){
   if(c<194||c>244)goto fallback;
   left=c<224?1:c<240?2:3;
   min=left==1?128:left==2?2048:65536;
   cp=c&(63>>left);
  }
  if(n+1<cap)out[n]=c;
  n++;
  if(!left&&n<cap)good=n;
 }
 if(encoded&&(!unicode||left))goto fallback;
 out[good]=0;return;
fallback:
 out[good]=0;
 if(encoded)out[0]=0;
}
static void display_title(char *out,size_t cap,const char *s,int remote){
 title_copy(out,cap,s,remote);
 if(remote&&!*out)title_copy(out,cap,s,0);
}
