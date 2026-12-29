#include <spawn.h>
#include <stdio.h>
#include <sys/wait.h>
#include <sys/resource.h>
extern char **environ;
int main(int c,char**v){pid_t p;int s;struct rusage u;posix_spawnp(&p,v[1],0,0,v+1,environ);wait4(p,&s,0,&u);fprintf(stderr,"%ld\n",u.ru_maxrss);return s?1:0;}
