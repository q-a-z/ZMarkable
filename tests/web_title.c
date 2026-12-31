#include "../app/src/web_title.h"
#include <assert.h>
#include <stdio.h>
int main(void){
 char b[384];
 display_title(b,sizeof b,"%D0%97%D0%B2%D1%91%D0%B7%D0%B4%D0%BD%D1%8B%D0%B9%20%D0%B0%D1%82%D0%BB%D0%B0%D1%81.%20%D0%9D%D0%BE%D1%87%D1%8C",1);
 assert(!strcmp(b,"Звёздный атлас. Ночь"));
 display_title(b,4,"%d0%b0%d0%b1",1);assert(!strcmp(b,"а"));
 display_title(b,sizeof b,"100% proof",1);assert(!strcmp(b,"100% proof"));
 display_title(b,sizeof b,"%D0%A5",0);assert(!strcmp(b,"%D0%A5"));
 display_title(b,sizeof b,"%FF%2F",1);assert(!strcmp(b,"%FF%2F"));
 display_title(b,sizeof b,"Книга 100%",1);assert(!strcmp(b,"Книга 100%"));
 puts("title tests passed");
}
