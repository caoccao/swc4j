/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17;

import com.caoccao.swc4j.ast.clazz.Swc4jAstClass;
import com.caoccao.swc4j.ast.clazz.Swc4jAstClassMethod;
import com.caoccao.swc4j.ast.clazz.Swc4jAstClassProp;
import com.caoccao.swc4j.ast.clazz.Swc4jAstConstructor;
import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.enums.Swc4jAstMethodKind;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.stmt.Swc4jAstTsInterfaceDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsMethodSignature;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.memory.PropertyInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.*;

/**
 * Names the accessors of properties and the methods in the class file.
 * <p>
 * The property {@code name} has the methods {@code getName()} and {@code setName()}. Another member can have the same
 * method, for example the property {@code Name} or a method {@code getName()}. A class can implement several interfaces and
 * inherit from another class, so the names have to be different in all interfaces of the program and in all classes that
 * extend each other. An accessor gets another name then, because Java code calls the method by its name.
 */
final class AccessorNameResolver {
    /**
     * The methods of {@link Object} without parameters that no class can override.
     */
    private static final Set<String> FINAL_METHODS = Set.of("getClass", "notify", "notifyAll", "wait");
    private final ByteCodeCompiler compiler;
    private final Map<String, Group> groups = new HashMap<>();

    /**
     * Instantiates a new accessor name resolver.
     *
     * @param compiler the compiler
     */
    AccessorNameResolver(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Can a method of the program not have its own name, because all objects have a final method with this name and these
     * parameters.
     *
     * @param compiler the compiler
     * @param jvmName  the name in the class file
     * @param pats     the parameters
     * @return true : yes, false : no
     * @throws Swc4jByteCodeCompilerException if the type of a parameter cannot be resolved
     */
    static boolean isFinalMethod(ByteCodeCompiler compiler, String jvmName, List<? extends ISwc4jAstPat> pats)
            throws Swc4jByteCodeCompilerException {
        if (!FINAL_METHODS.contains(jvmName)) {
            return false;
        }
        TypeResolver typeResolver = compiler.getTypeResolver();
        if (pats.isEmpty() || typeResolver.isOmittable(pats, 0)) {
            return true;
        }
        // wait(long) and wait(long, int)
        return "wait".equals(jvmName) && pats.size() <= 2
                && ConstantJavaType.ABBR_LONG.equals(typeResolver.extractParameterType(pats.get(0)));
    }

    /**
     * Is a name the one of a method that no class can override.
     *
     * @param name the name
     * @return true : yes, false : no
     */
    static boolean isFinalMethodName(String name) {
        return FINAL_METHODS.contains(name);
    }

    /**
     * Add the names that a class uses.
     *
     * @param typeInfo the class
     * @param clazz    the declaration
     * @throws Swc4jByteCodeCompilerException if a computed key cannot be resolved
     */
    void addClass(JavaTypeInfo typeInfo, Swc4jAstClass clazz) throws Swc4jByteCodeCompilerException {
        Group group = getGroup(typeInfo);
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstClassMethod classMethod && !classMethod.isStatic()) {
                String name = AstUtils.extractPropertyName(compiler, classMethod.getKey());
                if (name != null && classMethod.getKind() == Swc4jAstMethodKind.Method) {
                    addMethod(group, name,
                            classMethod.getFunction().getParams().stream().map(Swc4jAstParam::getPat).toList());
                } else if (name != null) {
                    group.members.add(name);
                }
            } else if (member instanceof Swc4jAstClassProp classProp && !classProp.isStatic()) {
                group.members.add(String.valueOf(AstUtils.extractPropertyName(compiler, classProp.getKey())));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    if (param instanceof Swc4jAstTsParamProp tsParamProp
                            && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        group.members.add(String.valueOf(compiler.getTypeResolver().extractParameterName(pat)));
                    }
                }
            }
        }
        typeInfo.getParentTypeInfos().stream().filter(JavaTypeInfo::isInterface)
                .forEach(interfaceInfo -> addInterface(group, interfaceInfo));
    }

    /**
     * Add an interface that a class implements with its parents.
     */
    private void addInterface(Group group, JavaTypeInfo interfaceInfo) {
        if (interfaceInfo.isDeclaredInTypeScript() && group.interfaces.add(interfaceInfo)) {
            interfaceInfo.getParentTypeInfos().forEach(parentTypeInfo -> addInterface(group, parentTypeInfo));
        }
    }

    /**
     * Add the names of the methods that an interface uses.
     *
     * @param interfaceDecl the declaration
     * @throws Swc4jByteCodeCompilerException if the name of a member is no constant
     */
    void addInterface(Swc4jAstTsInterfaceDecl interfaceDecl) throws Swc4jByteCodeCompilerException {
        Group group = groups.computeIfAbsent("", key -> new Group());
        for (ISwc4jAstTsTypeElement element : interfaceDecl.getBody().getBody()) {
            if (element instanceof Swc4jAstTsMethodSignature method) {
                addMethod(group, AstUtils.extractSignatureName(compiler, method.getKey()),
                        method.getParams().stream().map(ISwc4jAstPat.class::cast).toList());
            }
        }
    }

    private void addMethod(Group group, String name, List<? extends ISwc4jAstPat> pats) {
        String jvmName = JvmNameUtils.encode(name);
        group.methods.add(new JvmMethod(jvmName, pats.size()));
        for (int i = 0; i < pats.size(); i++) {
            if (compiler.getTypeResolver().isOmittable(pats, i)) {
                group.methods.add(new JvmMethod(jvmName, i));
            }
        }
    }

    /**
     * Forget the names of the last program.
     */
    void clear() {
        groups.clear();
    }

    /**
     * Get the names that the classes share that extend each other, or that all interfaces of the program share.
     */
    private Group getGroup(JavaTypeInfo typeInfo) {
        String name = "";
        for (JavaTypeInfo owner = typeInfo.isInterface() ? null : typeInfo; owner != null; ) {
            name = owner.getInternalName();
            String superClass = ClassHierarchyUtils.getSuperClass(compiler, name);
            JavaTypeInfo superTypeInfo = superClass == null
                    ? null : compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(superClass);
            owner = superTypeInfo != null && superTypeInfo.isDeclaredInTypeScript() ? superTypeInfo : null;
        }
        return groups.computeIfAbsent(name, key -> new Group());
    }

    /**
     * Get the name of a method in the class file. A method such as {@code setSize()} gets another name if the class
     * implements an interface with the property {@code size}, because the interface calls the property of the class then.
     *
     * @param typeInfo the class
     * @param name     the name in the source code
     * @param pats     the parameters
     * @return the name
     * @throws Swc4jByteCodeCompilerException if the type of a parameter cannot be resolved
     */
    String getMethodName(JavaTypeInfo typeInfo, String name, List<? extends ISwc4jAstPat> pats)
            throws Swc4jByteCodeCompilerException {
        String jvmName = JvmNameUtils.encode(name);
        Group group = getGroup(typeInfo);
        boolean isAccessor = group.interfaces.stream().anyMatch(interfaceInfo ->
                interfaceInfo.getProperties().entrySet().stream().anyMatch(entry -> {
            PropertyInfo property = entry.getValue();
            boolean getter = property.getter() != null && property.getter().methodName().equals(jvmName)
                    && (pats.isEmpty() || compiler.getTypeResolver().isOmittable(pats, 0));
            boolean setter = property.setter() != null && property.setter().methodName().equals(jvmName)
                    && (pats.size() == 1 || pats.size() > 1 && compiler.getTypeResolver().isOmittable(pats, 1));
            return (getter || setter) && (group.members.contains(entry.getKey())
                    || interfaceInfo.isOptionalMethod(getter ? property.getter() : property.setter()));
        }));
        return isAccessor || isFinalMethod(compiler, jvmName, pats)
                ? JvmNameUtils.getInternalName("method " + jvmName) : jvmName;
    }

    /** Reserve inherited final methods before assigning the shared names of interface accessors. */
    void reserveInheritedMethods(ISwc4jAstExpr parent) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo type = compiler.getTypeResolver().resolveClass(AstUtils.extractQualifiedName(parent));
        if (type != null && !type.isDeclaredInTypeScript()) {
            Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(type.getInternalName().replace('/', '.'));
            Group group = groups.computeIfAbsent("", key -> new Group());
            for (; clazz != null; clazz = clazz.getSuperclass()) {
                for (var method : clazz.getDeclaredMethods()) {
                    if (Modifier.isFinal(method.getModifiers())) {
                        group.methods.add(new JvmMethod(method.getName(), method.getParameterCount()));
                    }
                }
            }
        }
    }

    /**
     * Get the name of an accessor in the class file.
     *
     * @param typeInfo     the class or the interface
     * @param name         the name of the property
     * @param accessorName the usual name of the accessor
     * @param isGetter     true for the method that reads the property
     * @return the name
     */
    String getName(JavaTypeInfo typeInfo, String name, String accessorName, boolean isGetter) {
        Group group = getGroup(typeInfo);
        return group.names.computeIfAbsent(List.of(name, accessorName, isGetter), key -> {
            List<String> candidates = new ArrayList<>();
            for (JavaTypeInfo interfaceInfo : group.interfaces) {
                // An accessor of an interface can have another name already, which the class uses, too
                PropertyInfo propertyInfo = interfaceInfo.getProperty(name);
                MethodInfo accessor = propertyInfo == null ? null : isGetter ? propertyInfo.getter() : propertyInfo.setter();
                if (accessor != null && accessor.methodName().startsWith(isGetter ? "get$" : "set$")) {
                    candidates.add(accessor.methodName());
                }
            }
            candidates.add(accessorName);
            String jvmName = null;
            for (int i = 0; jvmName == null; i++) {
                String candidate = i < candidates.size() ? candidates.get(i)
                        : JvmNameUtils.getDistinctAccessorName(name, isGetter, i - candidates.size() + 1);
                JvmMethod method = new JvmMethod(candidate, isGetter ? 0 : 1);
                if (!isUsed(group, method, name)) {
                    group.accessors.put(method, name);
                    jvmName = candidate;
                }
            }
            return jvmName;
        });
    }

    private boolean isUsed(Group group, JvmMethod method, String propertyName) {
        return group.methods.contains(method) || !group.accessors.getOrDefault(method, propertyName).equals(propertyName)
                || method.parameterCount == 0 && FINAL_METHODS.contains(method.name)
                || group.interfaces.stream().anyMatch(interfaceInfo -> isUsed(interfaceInfo, method, propertyName));
    }

    /**
     * Does an interface have a method with the name of an accessor, which is not the accessor of the same property.
     */
    private boolean isUsed(JavaTypeInfo interfaceInfo, JvmMethod method, String propertyName) {
        PropertyInfo propertyInfo = interfaceInfo.getProperty(propertyName);
        List<MethodInfo> accessors = propertyInfo == null
                ? List.of() : Arrays.asList(propertyInfo.getter(), propertyInfo.setter());
        return interfaceInfo.getMethods().values().stream().flatMap(List::stream).anyMatch(methodInfo ->
                methodInfo.methodName().equals(method.name) && !accessors.contains(methodInfo)
                        && ScoreUtils.parseParameterDescriptors(methodInfo.descriptor()).size() == method.parameterCount);
    }

    /**
     * The types whose members need different names.
     */
    private static final class Group {
        /**
         * The names of the properties by accessor.
         */
        private final Map<JvmMethod, String> accessors = new HashMap<>();
        private final Set<JavaTypeInfo> interfaces = new LinkedHashSet<>();
        /**
         * The names of the fields and of the properties with accessors.
         */
        private final Set<String> members = new HashSet<>();
        private final Set<JvmMethod> methods = new HashSet<>();
        private final Map<List<Object>, String> names = new HashMap<>();
    }

    private record JvmMethod(String name, int parameterCount) {
    }
}
