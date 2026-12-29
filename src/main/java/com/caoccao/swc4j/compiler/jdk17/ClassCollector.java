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

import com.caoccao.swc4j.ast.clazz.*;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstFnDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeAnn;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassHierarchyUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.FieldInfo;
import com.caoccao.swc4j.compiler.memory.JavaType;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.memory.MemberAccess;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.*;

/**
 * Collects class declarations and registers their types, fields, constructors and methods in the type
 * registry for type inference and name resolution.
 */
public final class ClassCollector {
    private final ByteCodeCompiler compiler;
    /**
     * The numbers of the declared overloads by the names of the methods.
     */
    private final Map<String, Integer> declaredCounts = new HashMap<>();

    /**
     * Constructs a collector with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    public ClassCollector(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Get the name of a private member in the class file, where #name and name would be the same member.
     */
    private static String getJvmName(String name, Set<String> publicNames) {
        return publicNames.contains(name) ? MemberResolver.getPrivateName(name) : name;
    }

    private static Set<String> getMethodNames(Swc4jAstClass clazz) {
        Set<String> names = new HashSet<>();
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstClassMethod classMethod) {
                names.add(CodeGeneratorUtils.getMethodName(classMethod.getKey()));
            }
        }
        return names;
    }

    /**
     * Get the name that a private method has in the class file. It keeps its name unless another method has it.
     *
     * @param clazz the class
     * @param name  the name without #
     * @return the name in the class file
     */
    public static String getPrivateMethodName(Swc4jAstClass clazz, String name) {
        return getJvmName(name, getMethodNames(clazz));
    }

    /**
     * Add the signature of a method and those of the overloads for its default arguments.
     */
    private void addSignatures(
            List<MethodInfo> methodInfos,
            String name,
            String jvmName,
            List<ISwc4jAstPat> pats,
            String returnDescriptor,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access) throws Swc4jByteCodeCompilerException {
        StringBuilder parameterDescriptors = new StringBuilder("(");
        List<MethodInfo> overloads = new ArrayList<>();
        for (ISwc4jAstPat pat : pats) {
            if (compiler.getTypeResolver().hasDefaultValue(pat)) {
                overloads.add(new MethodInfo(jvmName, parameterDescriptors + ")" + returnDescriptor, returnDescriptor,
                        isStatic, false, false, access));
            }
            parameterDescriptors.append(compiler.getTypeResolver().extractParameterType(pat));
        }
        boolean isVarArgs = !pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat;
        methodInfos.add(new MethodInfo(jvmName, parameterDescriptors + ")" + returnDescriptor, returnDescriptor,
                isStatic, isVarArgs, isAbstract, access));
        methodInfos.addAll(overloads);
    }

    /**
     * Collect the members of classes. All types of the program are declared already, so the order of the
     * classes does not matter.
     *
     * @param declarations the declarations of the program
     * @throws Swc4jByteCodeCompilerException if a member is not valid
     */
    public void collect(List<DeclarationCollector.Declaration> declarations) throws Swc4jByteCodeCompilerException {
        declaredCounts.clear();
        List<ClassInfo> classInfos = new ArrayList<>();
        for (DeclarationCollector.Declaration declaration : declarations) {
            if (declaration.decl() instanceof Swc4jAstClassDecl classDecl) {
                String internalName = declaration.getQualifiedName(classDecl.getIdent().getSym()).replace('.', '/');
                classInfos.add(new ClassInfo(classDecl.getClazz(), declaration.packageName(),
                        compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName)));
            }
        }
        List<ClassMethodInfo> functions = new ArrayList<>();
        var functionRegistry = compiler.getMemory().getScopedStandaloneFunctionRegistry();
        for (String packageName : functionRegistry.getPackagesWithFunctions()) {
            String className = functionRegistry.getDummyClassName(packageName);
            String internalName = packageName.isEmpty() ? className : packageName.replace('.', '/') + "/" + className;
            ClassInfo classInfo = new ClassInfo(null, packageName,
                    compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName));
            for (Swc4jAstFnDecl fnDecl : functionRegistry.getFunctions(packageName)) {
                String name = fnDecl.getIdent().getSym();
                functions.add(new ClassMethodInfo(
                        classInfo, fnDecl.getFunction(), name, name, true, false, MemberAccess.PUBLIC));
            }
        }
        collectMembers(classInfos, functions);
    }

    private void collectConstructors(ClassInfo classInfo, Map<String, ClassInfo> pendingClasses)
            throws Swc4jByteCodeCompilerException {
        if (pendingClasses.remove(classInfo.typeInfo.getInternalName()) == null) {
            return;
        }
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, classInfo.typeInfo.getInternalName());
        ClassInfo superClassInfo = pendingClasses.get(superClass);
        if (superClassInfo != null) {
            collectConstructors(superClassInfo, pendingClasses);
        }
        List<MethodInfo> constructors = new ArrayList<>();
        inClass(classInfo, () -> {
            for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
                if (member instanceof Swc4jAstConstructor constructor) {
                    List<ISwc4jAstPat> pats = getConstructorPats(constructor);
                    if (constructor.getBody().isPresent()) {
                        addSignatures(constructors, ConstantJavaMethod.METHOD_INIT, ConstantJavaMethod.METHOD_INIT, pats,
                                ConstantJavaType.ABBR_VOID, false, false, MemberAccess.of(constructor.getAccessibility()));
                    }
                }
            }
        });
        if (constructors.isEmpty()) {
            // A class without a constructor takes the arguments of its superclass
            if (!ClassHierarchyUtils.isKnown(compiler, superClass)) {
                // Only the runtime knows the superclass
                constructors.add(new MethodInfo(ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V,
                        ConstantJavaType.ABBR_VOID, false, false));
            }
            for (MethodInfo superConstructor : compiler.getMemberResolver().getConstructors(superClass)) {
                if (superConstructor.access() != MemberAccess.PRIVATE) {
                    constructors.add(new MethodInfo(
                            ConstantJavaMethod.METHOD_INIT, superConstructor.descriptor(), ConstantJavaType.ABBR_VOID,
                            false, superConstructor.isVarArgs(), false, MemberAccess.PUBLIC));
                }
            }
        }
        for (MethodInfo constructor : constructors) {
            classInfo.typeInfo.addMethod(ConstantJavaMethod.METHOD_INIT, constructor);
        }
    }

    private void collectFields(ClassInfo classInfo) throws Swc4jByteCodeCompilerException {
        Set<String> publicNames = new HashSet<>();
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                publicNames.add(CodeGeneratorUtils.getMethodName(classProp.getKey()));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        publicNames.add(compiler.getTypeResolver().extractParameterName(pat));
                    }
                }
            }
        }
        JavaTypeInfo typeInfo = classInfo.typeInfo;
        for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
            if (member instanceof Swc4jAstClassProp classProp) {
                String name = CodeGeneratorUtils.getMethodName(classProp.getKey());
                typeInfo.addField(name, new FieldInfo(
                        name, getFieldDescriptor(classProp.getTypeAnn(), classProp.getValue()),
                        classProp.isStatic(), classProp.getValue(), MemberAccess.of(classProp.getAccessibility())));
            } else if (member instanceof Swc4jAstPrivateProp privateProp) {
                String name = privateProp.getKey().getName();
                typeInfo.addField(MemberResolver.getPrivateName(name), new FieldInfo(
                        getJvmName(name, publicNames), getFieldDescriptor(privateProp.getTypeAnn(), privateProp.getValue()),
                        privateProp.isStatic(), privateProp.getValue(), MemberAccess.PRIVATE));
            } else if (member instanceof Swc4jAstConstructor constructor) {
                for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
                    if (param instanceof Swc4jAstTsParamProp tsParamProp && tsParamProp.getParam() instanceof ISwc4jAstPat pat) {
                        String name = compiler.getTypeResolver().extractParameterName(pat);
                        if (name != null && !name.isEmpty() && typeInfo.getField(name) == null) {
                            typeInfo.addField(name, new FieldInfo(
                                    name, compiler.getTypeResolver().extractParameterType(pat), false,
                                    Optional.empty(), MemberAccess.of(tsParamProp.getAccessibility())));
                        }
                    }
                }
            }
        }
    }

    private void collectMembers(List<ClassInfo> classInfos, List<ClassMethodInfo> functions) throws Swc4jByteCodeCompilerException {
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> collectParents(classInfo));
        }
        for (ClassInfo classInfo : classInfos) {
            inClass(classInfo, () -> collectFields(classInfo));
        }
        Map<String, ClassInfo> pendingClasses = new LinkedHashMap<>();
        for (ClassInfo classInfo : classInfos) {
            pendingClasses.put(classInfo.typeInfo.getInternalName(), classInfo);
        }
        for (ClassInfo classInfo : classInfos) {
            collectConstructors(classInfo, pendingClasses);
        }
        // The result of a method without a type annotation can depend on the results of others
        List<ClassMethodInfo> pendingMethods = new ArrayList<>(functions);
        for (ClassInfo classInfo : classInfos) {
            Set<String> publicNames = getMethodNames(classInfo.clazz);
            for (ISwc4jAstClassMember member : classInfo.clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod) {
                    String name = CodeGeneratorUtils.getMethodName(classMethod.getKey());
                    pendingMethods.add(new ClassMethodInfo(classInfo, classMethod.getFunction(), name, name,
                            classMethod.isStatic(), classMethod.isAbstract(), MemberAccess.of(classMethod.getAccessibility())));
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod) {
                    String name = privateMethod.getKey().getName();
                    pendingMethods.add(new ClassMethodInfo(classInfo, privateMethod.getFunction(),
                            MemberResolver.getPrivateName(name), getJvmName(name, publicNames),
                            privateMethod.isStatic(), privateMethod.isAbstract(), MemberAccess.PRIVATE));
                }
            }
        }
        pendingMethods.removeIf(method -> method.function.getBody().isEmpty() && !method.isAbstract);
        for (boolean isAnnotated : new boolean[]{true, false}) {
            int pendingCount;
            do {
                pendingCount = pendingMethods.size();
                Iterator<ClassMethodInfo> iterator = pendingMethods.iterator();
                while (iterator.hasNext()) {
                    ClassMethodInfo method = iterator.next();
                    if ((!isAnnotated || method.function.getReturnType().isPresent()) && collectMethod(method)) {
                        iterator.remove();
                    }
                }
            } while (pendingMethods.size() < pendingCount);
        }
        // An error in one of the remaining methods is reported when its code is generated
    }

    private boolean collectMethod(ClassMethodInfo method) throws Swc4jByteCodeCompilerException {
        boolean[] collected = {true};
        inClass(method.classInfo, () -> {
            CompilationContext context = compiler.getMemory().pushCompilationContext(method.isStatic);
            TypeParameterScope typeParameterScope = method.function.getTypeParams()
                    .map(TypeParameterScope::fromDecl).orElse(null);
            try {
                context.enterClass(method.classInfo.typeInfo.getInternalName(), method.isStatic);
                TypeParameterScope classTypeParameterScope = method.classInfo.clazz == null ? null
                        : method.classInfo.clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
                context.pushTypeParameterScope(classTypeParameterScope);
                context.pushTypeParameterScope(typeParameterScope);
                compiler.getVariableAnalyzer().analyzeParameters(method.function);
                if (method.function.getReturnType().isEmpty() && method.function.getBody().isPresent()) {
                    compiler.getVariableAnalyzer().analyzeVariableDeclarations(method.function.getBody().get());
                }
                ReturnTypeInfo returnTypeInfo = compiler.getTypeResolver()
                        .analyzeReturnType(method.function, method.function.getBody().orElse(null));
                List<ISwc4jAstPat> pats = new ArrayList<>();
                for (Swc4jAstParam param : method.function.getParams()) {
                    pats.add(param.getPat());
                }
                List<MethodInfo> methodInfos = new ArrayList<>();
                addSignatures(methodInfos, method.name, method.jvmName, pats,
                        TypeConversionUtils.getReturnDescriptor(returnTypeInfo),
                        method.isStatic, method.isAbstract, method.access);
                // A declared method wins over an overload for default arguments
                List<MethodInfo> overloads = method.classInfo.typeInfo.getMethods()
                        .computeIfAbsent(method.name, name -> new ArrayList<>());
                overloads.add(declaredCounts.merge(
                        method.classInfo.typeInfo.getInternalName() + "." + method.name, 1, Integer::sum) - 1, methodInfos.get(0));
                overloads.addAll(methodInfos.subList(1, methodInfos.size()));
            } catch (Swc4jByteCodeCompilerException e) {
                collected[0] = false;
            } finally {
                compiler.getMemory().popCompilationContext();
            }
        });
        return collected[0];
    }

    private void collectParents(ClassInfo classInfo) {
        classInfo.clazz.getSuperClass().map(this::resolveParentTypeInfo).ifPresent(classInfo.typeInfo::addParentTypeInfo);
        for (Swc4jAstTsExprWithTypeArgs implementsExpr : classInfo.clazz.getImplements()) {
            JavaTypeInfo parentTypeInfo = resolveParentTypeInfo(implementsExpr.getExpr());
            if (parentTypeInfo != null) {
                classInfo.typeInfo.addParentTypeInfo(parentTypeInfo);
            }
        }
    }

    private List<ISwc4jAstPat> getConstructorPats(Swc4jAstConstructor constructor) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> pats = new ArrayList<>();
        for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
            pats.add(CodeGeneratorUtils.getConstructorPat(compiler, param));
        }
        return pats;
    }

    private String getFieldDescriptor(Optional<Swc4jAstTsTypeAnn> typeAnn, Optional<ISwc4jAstExpr> initializer)
            throws Swc4jByteCodeCompilerException {
        if (typeAnn.isPresent()) {
            return compiler.getTypeResolver().mapTsTypeToDescriptor(typeAnn.get().getTypeAnn());
        }
        if (initializer.isPresent()) {
            try {
                String descriptor = compiler.getTypeResolver().inferTypeFromExpr(initializer.get());
                if (descriptor != null) {
                    return descriptor;
                }
            } catch (Swc4jByteCodeCompilerException e) {
                // The type of the initializer is not known yet, so the field holds any object
            }
        }
        return ConstantJavaType.LJAVA_LANG_OBJECT;
    }

    private void inClass(ClassInfo classInfo, Action action) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope = classInfo.clazz == null ? null
                : classInfo.clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        compiler.getMemory().getScopedPackage().enterPackage(classInfo.packageName);
        context.pushTypeParameterScope(typeParameterScope);
        context.pushClass(classInfo.typeInfo.getInternalName());
        try {
            action.run();
        } finally {
            context.popClass();
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            compiler.getMemory().getScopedPackage().exitScope();
        }
    }

    /**
     * Register a class expression in the scoped type registry using the specified package.
     *
     * @param classDecl      the class declaration wrapping the class expression
     * @param currentPackage the current package name
     * @throws Swc4jByteCodeCompilerException if processing fails
     */
    public void registerClassExpr(Swc4jAstClassDecl classDecl, String currentPackage) throws Swc4jByteCodeCompilerException {
        JavaTypeInfo typeInfo = registerType(new DeclarationCollector.Declaration(classDecl, currentPackage, true),
                classDecl.getIdent().getSym(), JavaType.CLASS);
        collectMembers(List.of(new ClassInfo(classDecl.getClazz(), currentPackage, typeInfo)), List.of());
    }

    /**
     * Register a type of the program without its members.
     *
     * @param declaration the declaration of the type
     * @param name        the simple name
     * @param type        the kind of the type
     * @return the type
     */
    public JavaTypeInfo registerType(DeclarationCollector.Declaration declaration, String name, JavaType type) {
        String qualifiedName = declaration.getQualifiedName(name);
        JavaTypeInfo typeInfo = new JavaTypeInfo(name, declaration.packageName(), qualifiedName.replace('.', '/'), type);
        typeInfo.setDeclaredInTypeScript(true);
        typeInfo.setExported(declaration.isExported());
        var registry = compiler.getMemory().getScopedJavaTypeRegistry();
        registry.registerClass(name, typeInfo);
        registry.registerClass(qualifiedName, typeInfo);
        var typeAliasRegistry = compiler.getMemory().getScopedTypeAliasRegistry();
        if (declaration.isExported()) {
            typeAliasRegistry.registerAlias(name, qualifiedName);
        }
        typeAliasRegistry.registerAlias(qualifiedName, qualifiedName);
        return typeInfo;
    }

    /**
     * Resolves a parent type (class or interface) from an expression.
     * First checks the type registry, then falls back to a type that the program does not declare.
     *
     * @param expr the expression representing the parent type
     * @return JavaTypeInfo for the parent, or null if not resolvable
     */
    private JavaTypeInfo resolveParentTypeInfo(ISwc4jAstExpr expr) {
        String qualifiedName = AstUtils.extractQualifiedName(expr);
        if (qualifiedName == null) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolve(qualifiedName);
        if (typeInfo != null) {
            return typeInfo;
        }
        String resolvedName = compiler.getMemory().getScopedTypeAliasRegistry().resolve(qualifiedName);
        if (resolvedName != null) {
            qualifiedName = resolvedName;
        }
        int lastDot = qualifiedName.lastIndexOf('.');
        return new JavaTypeInfo(
                qualifiedName.substring(lastDot + 1),
                lastDot > 0 ? qualifiedName.substring(0, lastDot) : "",
                qualifiedName.replace('.', '/'));
    }

    @FunctionalInterface
    private interface Action {
        void run() throws Swc4jByteCodeCompilerException;
    }

    private record ClassInfo(Swc4jAstClass clazz, String packageName, JavaTypeInfo typeInfo) {
    }

    /**
     * @param name    the name in the registry
     * @param jvmName the name in the class file
     */
    private record ClassMethodInfo(
            ClassInfo classInfo,
            Swc4jAstFunction function,
            String name,
            String jvmName,
            boolean isStatic,
            boolean isAbstract,
            MemberAccess access) {
    }
}
